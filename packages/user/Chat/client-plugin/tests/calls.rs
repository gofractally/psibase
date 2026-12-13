//! CALLS, with played pages: an in-test INTRODUCER (what `dock.peer` and the
//! node do: a blob to every instance of an account, or to one), in-test DATA
//! CHANNELS, and in-test CALL CONNECTIONS (what an RTCPeerConnection with
//! sound and pictures does as far as the plugin is told: a description
//! that names a certificate, and the two fingerprints of the connection
//! that stands).

mod common;

use chat_client_plugin::api::{CallInfo, Channel, OutPicture};
use chat_core::call::{CONNECT_MS, FRESH_MS, RING_GRACE_MS, RING_MS};
use common::*;
use psibase_client_plugin::message::open_envelope;
use std::collections::BTreeMap;

struct Node<'a> {
    peer: &'a Peer,
    instance: String,
    open: bool,
    /// The newest `call` event.
    call: Option<CallInfo>,
    /// Every state a call was in here, in order.
    states: Vec<String>,
}

/// One end of a call's connection, as its page has it.
#[derive(Clone)]
struct End {
    node: usize,
    call: String,
    leg: String,
    local: [u8; 32],
    remote: Option<[u8; 32]>,
}

#[derive(Default)]
struct Link {
    offerer: usize,
    answerer: Option<usize>,
    open: bool,
}

#[derive(Default)]
struct Net<'a> {
    nodes: Vec<Node<'a>>,
    ends: Vec<End>,
    links: BTreeMap<String, Link>,
    /// No data channel is made (the pages answer no `rtc_offer`).
    no_channels: bool,
    /// Somebody is in the middle of every call connection that stands now: each side sees another certificate.
    mitm: bool,
    /// The page of this node says its own end of a connection has a certificate nobody signed.
    lie: Option<usize>,
    /// Blobs through the introducer by type, and frames over channels by type.
    blobs: Vec<(usize, String, String)>,
    frames: Vec<(usize, String)>,
    /// Every blob that went through the introducer: (from node, to, instance, bytes).
    tape: Vec<(usize, String, String, Vec<u8>)>,
    /// Nothing is delivered (the signals wait: two devices act "at once").
    hold: bool,
    held: Vec<(usize, String, String, Vec<u8>)>,
}

fn colons(fp: &[u8; 32]) -> String {
    fp.iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn sdp(what: &str, fp: &[u8; 32]) -> String {
    format!("v=0\r\ns={what}\r\na=group:BUNDLE 0 1\r\nm=audio 9 UDP/TLS/RTP/SAVPF 111\r\na=fingerprint:sha-256 {0}\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\na=fingerprint:sha-256 {0}\r\n", colons(fp))
}

fn cert(leg: &str, node: usize) -> [u8; 32] {
    chat_core::keys::digest(leg.as_bytes(), &[node as u8])
}

fn fingerprint(cid: &str, node: usize) -> Vec<u8> {
    chat_core::keys::digest(cid.as_bytes(), &[node as u8]).to_vec()
}

impl<'a> Net<'a> {
    fn open(&mut self, peer: &'a Peer) -> usize {
        let at = self.nodes.len();
        self.nodes.push(Node {
            peer,
            instance: format!("{:016x}", 0xa0 + at),
            open: true,
            call: None,
            states: Vec::new(),
        });
        peer.done("intro_state", (true,));
        at
    }

    fn deliver(&mut self, at: usize, to: &str, instance: &str, bytes: &[u8]) {
        let (user, from_instance) = (
            self.nodes[at].peer.user.clone(),
            self.nodes[at].instance.clone(),
        );
        for other in 0..self.nodes.len() {
            let node = &self.nodes[other];
            if other != at
                && node.open
                && node.peer.user == to
                && (instance.is_empty() || instance == node.instance)
            {
                node.peer.done(
                    "peer_in",
                    (user.clone(), from_instance.clone(), bytes.to_vec()),
                );
            }
        }
    }

    /// What was held is delivered.
    fn release(&mut self) {
        self.hold = false;
        for (at, to, instance, bytes) in std::mem::take(&mut self.held) {
            self.deliver(at, &to, &instance, &bytes);
        }
    }

    fn step(&mut self) -> bool {
        let mut any = false;
        for at in 0..self.nodes.len() {
            if !self.nodes[at].open {
                self.nodes[at].peer.take_events();
                continue;
            }
            for (event, body) in self.nodes[at].peer.take_events() {
                match event.as_str() {
                    "peer_send" => {
                        let (to, instance, bytes): (String, String, Vec<u8>) =
                            psio::from_pssz(&body).unwrap();
                        assert!(
                            bytes.len() <= 4096,
                            "the introducer passes at most 4096 bytes"
                        );
                        let header = open_envelope(&bytes).unwrap();
                        // (The dock passes what the schema names, sealed where it says so: a call's signals are sealed.)
                        assert!(
                            matches!(
                                (header.r#type.as_str(), header.sealed),
                                ("intro" | "call" | "call-offer" | "call-answer", true)
                                    | ("part", false)
                            ),
                            "{}",
                            header.r#type
                        );
                        assert_eq!((header.version, header.id), (4, None));
                        self.blobs.push((at, to.clone(), header.r#type.clone()));
                        self.tape
                            .push((at, to.clone(), instance.clone(), bytes.clone()));
                        if self.hold {
                            self.held.push((at, to, instance, bytes));
                        } else {
                            self.deliver(at, &to, &instance, &bytes);
                        }
                        any = true;
                    }
                    "call" => {
                        let (info,): (CallInfo,) = psio::from_pssz(&body).unwrap();
                        if self.nodes[at].states.last() != Some(&info.state) {
                            self.nodes[at].states.push(info.state.clone());
                        }
                        self.nodes[at].call = Some(info);
                    }
                    "call_offer" => {
                        let (call, leg, _account): (String, String, String) =
                            psio::from_pssz(&body).unwrap();
                        let local = cert(&leg, at);
                        self.ends.push(End {
                            node: at,
                            call: call.clone(),
                            leg: leg.clone(),
                            local,
                            remote: None,
                        });
                        self.nodes[at]
                            .peer
                            .done("call_local", (call, leg, sdp("offer", &local)));
                        any = true;
                    }
                    "call_answer" => {
                        let (call, leg, _account, offer): (String, String, String, String) =
                            psio::from_pssz(&body).unwrap();
                        let local = cert(&leg, at);
                        let remote = chat_core::call::sdp_fingerprint(&offer)
                            .expect("the offer as it was made");
                        self.ends.push(End {
                            node: at,
                            call: call.clone(),
                            leg: leg.clone(),
                            local,
                            remote: Some(remote),
                        });
                        self.nodes[at]
                            .peer
                            .done("call_local", (call, leg, sdp("answer", &local)));
                        any = true;
                    }
                    "call_accept" => {
                        let (call, leg, answer): (String, String, String) =
                            psio::from_pssz(&body).unwrap();
                        let remote = chat_core::call::sdp_fingerprint(&answer)
                            .expect("the answer as it was made");
                        let Some(mine) = self
                            .ends
                            .iter_mut()
                            .find(|end| end.node == at && end.leg == leg)
                        else {
                            continue;
                        };
                        mine.remote = Some(remote);
                        let mine = mine.clone();
                        // THE CONNECTION STANDS at both ends: each page reads the fingerprints of what it applied.
                        // With somebody in the middle, each end's "remote" certificate is the middle's.
                        let theirs = self.ends.iter().find(|end| end.local == remote).cloned();
                        let seen = |real: [u8; 32]| if self.mitm { [0x66; 32] } else { real };
                        let own = |node: usize, real: [u8; 32]| {
                            if self.lie == Some(node) {
                                [0x13; 32]
                            } else {
                                real
                            }
                        };
                        // (The answering end first: its connection stands when its answer was applied.)
                        if let Some(theirs) =
                            theirs.filter(|end| self.nodes[end.node].open && self.lie != Some(at))
                        {
                            self.nodes[theirs.node].peer.done(
                                "call_connected",
                                (
                                    theirs.call,
                                    theirs.leg,
                                    own(theirs.node, theirs.local).to_vec(),
                                    seen(mine.local).to_vec(),
                                ),
                            );
                        }
                        self.nodes[at].peer.done(
                            "call_connected",
                            (
                                call,
                                leg,
                                own(at, mine.local).to_vec(),
                                seen(remote).to_vec(),
                            ),
                        );
                        any = true;
                    }
                    "call_close" => {
                        let (_call, leg): (String, String) = psio::from_pssz(&body).unwrap();
                        self.ends.retain(|end| !(end.node == at && end.leg == leg));
                    }
                    "rtc_offer" if !self.no_channels => {
                        let (cid, _account, _device): (String, String, String) =
                            psio::from_pssz(&body).unwrap();
                        self.links.insert(
                            cid.clone(),
                            Link {
                                offerer: at,
                                answerer: None,
                                open: false,
                            },
                        );
                        self.nodes[at]
                            .peer
                            .done("rtc_local", (cid.clone(), format!("offer of {cid}")));
                        any = true;
                    }
                    "rtc_answer" if !self.no_channels => {
                        let (cid, _account, _device, _sdp): (String, String, String, String) =
                            psio::from_pssz(&body).unwrap();
                        let Some(link) = self.links.get_mut(&cid) else {
                            continue;
                        };
                        link.answerer = Some(at);
                        self.nodes[at]
                            .peer
                            .done("rtc_local", (cid.clone(), format!("answer of {cid}")));
                        any = true;
                    }
                    "rtc_accept" => {
                        let (cid, _sdp): (String, String) = psio::from_pssz(&body).unwrap();
                        let Some(link) = self.links.get_mut(&cid) else {
                            continue;
                        };
                        link.open = true;
                        let (a, b) = (link.offerer, link.answerer.unwrap());
                        self.nodes[a].peer.done(
                            "rtc_open",
                            (cid.clone(), fingerprint(&cid, a), fingerprint(&cid, b)),
                        );
                        self.nodes[b].peer.done(
                            "rtc_open",
                            (cid.clone(), fingerprint(&cid, b), fingerprint(&cid, a)),
                        );
                        any = true;
                    }
                    "rtc_send" => {
                        let (cid, bytes): (String, Vec<u8>) = psio::from_pssz(&body).unwrap();
                        assert!(bytes.len() <= 16 * 1024, "a frame is at most 16 KiB");
                        self.frames
                            .push((at, open_envelope(&bytes).unwrap().r#type));
                        let Some(link) = self.links.get(&cid).filter(|link| link.open) else {
                            continue;
                        };
                        let other = if link.offerer == at {
                            link.answerer.unwrap()
                        } else {
                            link.offerer
                        };
                        if self.nodes[other].open {
                            self.nodes[other].peer.done("rtc_frame", (cid, bytes));
                            any = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        any
    }

    /// The pages, the introducer, the channels: until nothing moves. No page calls `sync`.
    fn run(&mut self) {
        for _ in 0..10_000 {
            if !self.step() {
                return;
            }
        }
        panic!("the pages never came to rest");
    }

    /// Time passes on every device; what their timers do is carried.
    fn wait(&mut self, ms: u64) {
        for node in &self.nodes {
            node.peer.wait(ms);
        }
        self.run();
    }

    fn call(&self, at: usize) -> &CallInfo {
        self.nodes[at]
            .call
            .as_ref()
            .expect("a call was told of here")
    }
    fn state(&self, at: usize) -> (&str, &str) {
        let call = self.call(at);
        (call.state.as_str(), call.reason.as_str())
    }
    /// How many blobs of a type went through the introducer; frames over channels.
    fn blobs(&self, kind: &str) -> usize {
        self.blobs.iter().filter(|(_, _, of)| of == kind).count()
    }
    fn frames(&self, kind: &str) -> usize {
        self.frames.iter().filter(|(_, of)| of == kind).count()
    }
}

fn start(peer: &Peer, conv: &str, video: bool) -> String {
    peer.call("call_start", (conv.to_string(), video))
}
fn accept(peer: &Peer, call: &str) {
    peer.done("call_accept", (call.to_string(), true))
}
fn hangup(peer: &Peer, call: &str) {
    peer.done("call_hangup", (call.to_string(),))
}
fn second_device(world: &World, user: &str) -> Peer {
    let peer = Peer::start(
        &world.chain,
        user,
        psibase_client_plugin::store::Store::default(),
    );
    assert_eq!(peer.open().keys, "ready");
    peer
}
fn transactions(world: &World) -> usize {
    world.chain(|chain| chain.applied.len())
}
/// The call lines of a conversation: (who called, note, text).
fn call_lines(peer: &Peer, conv: &str) -> Vec<(String, String, String)> {
    peer.lines(conv)
        .into_iter()
        .filter(|line| line.kind == "call")
        .map(|line| (line.from, line.note, line.text))
        .collect()
}
fn verified_channels(peer: &Peer, with: &str) -> usize {
    peer.call::<_, Vec<Channel>>("channels", ())
        .into_iter()
        .filter(|channel| channel.verified && channel.account == with)
        .count()
}

/// alice and bob know each other (each opened the conversation of the two).
fn pair<'a>(world: &World, alice: &'a Peer, bob: &'a Peer) -> String {
    let conv = alice.open_dm(&bob.user);
    assert_eq!(bob.open_dm(&alice.user), conv);
    world.settle(&[alice, bob]);
    conv
}

#[test]
fn a_call_rings_on_every_device_of_the_account_and_answering_on_one_stops_the_others() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let (alice2, bob2) = (second_device(&world, "alice"), second_device(&world, "bob"));
    let conv = pair(&world, &alice, &bob);
    bob2.open_dm("alice");
    let mut net = Net::default();
    let (a, b, a2, b2) = (
        net.open(&alice),
        net.open(&bob),
        net.open(&alice2),
        net.open(&bob2),
    );
    net.run();
    // (Alice opens the conversation: a data channel to each of bob's devices. Each account's own two have one too.)
    alice.info(&conv);
    net.run();
    assert_eq!(
        (
            verified_channels(&alice, "bob"),
            verified_channels(&bob, "bob"),
            verified_channels(&alice, "alice")
        ),
        (2, 1, 1)
    );
    let before = transactions(&world);
    let (blobs, frames) = (net.blobs.len(), net.frames.len());

    let call = start(&alice, &conv, true);
    net.run();
    // BOTH of bob's devices ring; alice's own other device was told nothing.
    assert_eq!(
        (net.state(a), net.state(b), net.state(b2)),
        (("ringing-out", ""), ("ringing-in", ""), ("ringing-in", ""))
    );
    assert!(
        net.nodes[a2].call.is_none(),
        "the caller's own other device does not ring"
    );
    assert!(
        net.call(a).outgoing
            && net.call(a).video
            && !net.call(b).outgoing
            && net.call(b).from == "alice"
    );
    assert_eq!(net.call(a).peers[0].state, "ringing");
    assert!(!net.call(a).verified && !net.call(b).verified);

    // Bob accepts on his first device: the other stops and says where it was answered.
    accept(&bob, &call);
    net.run();
    assert_eq!(
        (net.state(a), net.state(b), net.state(b2)),
        (
            ("active", ""),
            ("active", ""),
            ("ended", "answered-elsewhere")
        )
    );
    // VERIFIED at both ends: each connection's fingerprints are the ones the two accounts signed.
    assert!(net.call(a).verified && net.call(b).verified);
    assert_eq!(
        (
            net.call(a).peers.len(),
            net.call(a).peers[0].state.as_str(),
            net.call(a).peers[0].verified
        ),
        (1, "active", true)
    );
    assert_eq!(net.nodes[a].states, ["ringing-out", "connecting", "active"]);
    assert_eq!(net.nodes[b].states, ["ringing-in", "connecting", "active"]);
    // What each sends is told to the other: mute, camera.
    alice.done("call_media", (call.clone(), false, true));
    net.run();
    assert_eq!(
        (net.call(b).peers[0].audio, net.call(b).peers[0].video),
        (false, true)
    );
    assert_eq!((net.call(a).audio, net.call(a).camera), (false, true));

    // Three minutes and twelve seconds; alice hangs up: over at both, with its line on every device of both.
    net.wait(192_000);
    hangup(&alice, &call);
    net.run();
    assert_eq!((net.state(a), net.state(b)), (("ended", ""), ("ended", "")));
    for peer in [&alice, &bob, &alice2, &bob2] {
        assert_eq!(
            call_lines(peer, &conv),
            [(
                "alice".to_string(),
                "answered".to_string(),
                "video 192".to_string()
            )],
            "{}",
            peer.user
        );
    }
    // NO TRANSACTION, and nothing waits for one.
    assert_eq!(transactions(&world), before);
    for peer in [&alice, &bob, &alice2, &bob2] {
        assert_eq!(peer.status().pending, 0);
    }
    // HOW IT TRAVELLED: the offer to the ACCOUNT through the introducer (in parts or whole) and over every
    // channel to it; what is for one device over the channel to that device alone.
    println!("COST a call of two, with channels: {} blobs through the introducer, {} frames over channels", net.blobs.len() - blobs, net.frames.len() - frames);
    assert!(
        net.frames("call-offer") == 2 && net.frames("call-answer") == 1,
        "{:?}",
        net.frames
    );
    assert_eq!(
        net.blobs("call-answer"),
        0,
        "the answer goes over the channel to the device that called"
    );
    // Nobody is in a call any more.
    assert!(alice
        .call::<_, Vec<CallInfo>>("calls", ())
        .iter()
        .all(|call| call.state == "ended"));
}

#[test]
fn with_no_channel_a_call_goes_through_the_introducer_alone_and_costs_no_transaction() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = pair(&world, &alice, &bob);
    let mut net = Net {
        no_channels: true,
        ..Net::default()
    };
    let (a, b) = (net.open(&alice), net.open(&bob));
    net.run();
    assert_eq!(verified_channels(&alice, "bob"), 0);
    let before = (transactions(&world), net.blobs.len());
    let call = start(&alice, &conv, false);
    net.run();
    accept(&bob, &call);
    net.run();
    assert_eq!(
        (net.state(a), net.state(b)),
        (("active", ""), ("active", ""))
    );
    assert!(net.call(a).verified && net.call(b).verified && !net.call(a).video);
    net.wait(7_000);
    hangup(&bob, &call);
    net.run();
    assert_eq!((net.state(a), net.state(b)), (("ended", ""), ("ended", "")));
    assert_eq!(
        call_lines(&alice, &conv),
        [(
            "alice".to_string(),
            "answered".to_string(),
            "voice 7".to_string()
        )]
    );
    assert_eq!(call_lines(&bob, &conv), call_lines(&alice, &conv));
    assert_eq!(transactions(&world), before.0);
    println!(
        "COST a call of two, no channel: {} blobs through the introducer ({:?})",
        net.blobs.len() - before.1,
        net.blobs[before.1..]
            .iter()
            .map(|blob| blob.2.as_str())
            .collect::<Vec<_>>()
    );
    assert!(net.frames.is_empty());
}

#[test]
fn a_decline_on_one_device_declines_for_the_account() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let bob2 = second_device(&world, "bob");
    let conv = pair(&world, &alice, &bob);
    bob2.open_dm("alice");
    let mut net = Net::default();
    let (a, b, b2) = (net.open(&alice), net.open(&bob), net.open(&bob2));
    net.run();
    let call = start(&alice, &conv, false);
    net.run();
    bob2.done("call_decline", (call.clone(),));
    net.run();
    assert_eq!(
        (net.state(a), net.state(b2), net.state(b)),
        (
            ("ended", "declined"),
            ("ended", "declined"),
            ("ended", "declined-elsewhere")
        )
    );
    for peer in [&alice, &bob, &bob2] {
        assert_eq!(
            call_lines(peer, &conv),
            [(
                "alice".to_string(),
                "declined".to_string(),
                "voice 0".to_string()
            )],
            "{}",
            peer.user
        );
    }
    // It was never accepted: no connection was made at bob's, nothing was verified.
    assert!(
        !net.nodes[b].states.contains(&"connecting".to_string())
            && !net.nodes[a].states.contains(&"active".to_string())
    );
    assert_eq!(transactions(&world), 0);
    // Accepting what does not ring any more is refused.
    assert!(bob
        .try_done("call_accept", (call, true))
        .unwrap_err()
        .contains("does not ring here"));
}

#[test]
fn a_call_nobody_answers_is_missed_there_and_no_answer_here() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = pair(&world, &alice, &bob);
    let mut net = Net::default();
    let (a, b) = (net.open(&alice), net.open(&bob));
    net.run();
    start(&alice, &conv, true);
    net.run();
    net.wait(RING_MS - 5_000);
    assert_eq!(
        (net.state(a), net.state(b)),
        (("ringing-out", ""), ("ringing-in", ""))
    );
    net.wait(5_000);
    assert_eq!(
        (net.state(a), net.state(b)),
        (("ended", "no-answer"), ("ended", "missed"))
    );
    assert_eq!(
        call_lines(&alice, &conv),
        [(
            "alice".to_string(),
            "no-answer".to_string(),
            "video 0".to_string()
        )]
    );
    assert_eq!(
        call_lines(&bob, &conv),
        [(
            "alice".to_string(),
            "missed".to_string(),
            "video 0".to_string()
        )]
    );
    // A missed call counts as unread there; reading the conversation reads it.
    assert_eq!(
        (
            bob.conv(&conv).unwrap().unread,
            bob.conv(&conv).unwrap().last_text
        ),
        (1, "Missed call".to_string())
    );
    assert_eq!(alice.conv(&conv).unwrap().unread, 0);
    world.settle(&[&alice, &bob]);
    assert_eq!(
        transactions(&world),
        0,
        "both were here: nothing of it is a transaction"
    );

    // THE CALLER'S WORD IS LOST (its page closed while it rang): the device that rings stops by itself.
    start(&alice, &conv, false);
    net.run();
    net.nodes[a].open = false;
    net.wait(RING_MS + RING_GRACE_MS);
    assert_eq!(net.state(b), ("ended", "missed"));
    assert_eq!(call_lines(&bob, &conv).len(), 2);

    // The caller hangs up before an answer: cancelled here, missed there.
    net.nodes[a].open = true;
    net.run();
    let call = start(&alice, &conv, false);
    net.run();
    hangup(&alice, &call);
    net.run();
    assert_eq!(
        (net.state(a), net.state(b)),
        (("ended", "cancelled"), ("ended", "missed"))
    );
    assert_eq!(call_lines(&alice, &conv).last().unwrap().1, "cancelled");
}

#[test]
fn a_call_to_an_account_with_no_device_open_tells_it_by_the_mailbox() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = pair(&world, &alice, &bob);
    let mut net = Net::default();
    let a = net.open(&alice);
    net.run();
    let before = transactions(&world);
    start(&alice, &conv, false);
    net.run();
    net.wait(RING_MS);
    // Nobody rang at all: no device of bob's is open.
    assert_eq!(net.state(a), ("ended", "unreachable"));
    assert_eq!(
        call_lines(&alice, &conv),
        [(
            "alice".to_string(),
            "no-answer".to_string(),
            "voice 0".to_string()
        )]
    );
    // THE ONE TRANSACTION of a call: "you missed a call", sealed, by the mailbox, when the page next syncs.
    world.settle(&[&alice]);
    assert_eq!(transactions(&world), before + 1);
    // Bob opens Chat later: the call he missed stands in the conversation, at the time it rang.
    world.settle(&[&bob, &alice]);
    assert_eq!(
        call_lines(&bob, &conv),
        [(
            "alice".to_string(),
            "missed".to_string(),
            "voice 0".to_string()
        )]
    );
    assert_eq!(bob.conv(&conv).unwrap().unread, 1);
}

#[test]
fn a_device_in_a_call_is_busy_for_another_caller() {
    let world = World::new();
    let (alice, bob, carol) = (
        world.member("alice"),
        world.member("bob"),
        world.member("carol"),
    );
    let conv = pair(&world, &alice, &bob);
    let with_carol = pair(&world, &carol, &bob);
    let mut net = Net::default();
    let (a, b, c) = (net.open(&alice), net.open(&bob), net.open(&carol));
    net.run();
    let call = start(&alice, &conv, false);
    net.run();
    accept(&bob, &call);
    net.run();
    assert_eq!(net.state(b), ("active", ""));
    start(&carol, &with_carol, false);
    net.run();
    assert_eq!(net.state(c), ("ended", "busy"));
    // Bob's call goes on; he finds carol's call as one he missed.
    assert_eq!(
        (net.state(a), net.state(b)),
        (("active", ""), ("active", ""))
    );
    assert_eq!(
        call_lines(&bob, &with_carol),
        [(
            "carol".to_string(),
            "missed".to_string(),
            "voice 0".to_string()
        )]
    );
    assert_eq!(
        call_lines(&carol, &with_carol),
        [(
            "carol".to_string(),
            "busy".to_string(),
            "voice 0".to_string()
        )]
    );
    // And bob cannot start a second call himself.
    assert!(bob
        .try_call::<_, String>("call_start", (with_carol.clone(), false))
        .unwrap_err()
        .contains("in a call already"));
}

#[test]
fn when_both_call_each_other_at_once_the_lower_accounts_call_stands_and_is_answered_at_once() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let bob2 = second_device(&world, "bob");
    let conv = pair(&world, &alice, &bob);
    bob2.open_dm("alice");
    assert!(account("alice") < account("bob"));
    let mut net = Net {
        no_channels: true,
        ..Net::default()
    };
    let (a, b, b2) = (net.open(&alice), net.open(&bob), net.open(&bob2));
    net.run();
    // BOTH PRESS CALL before either hears of the other's.
    net.hold = true;
    let of_alice = start(&alice, &conv, true);
    let of_bob = start(&bob, &conv, false);
    net.run();
    assert_eq!(
        (net.state(a), net.state(b)),
        (("ringing-out", ""), ("ringing-out", ""))
    );
    net.release();
    net.run();
    // ONE call, alice's (the lower account): bob's own was withdrawn and he answered hers without ringing.
    assert_eq!(
        (net.call(a).call.as_str(), net.call(b).call.as_str()),
        (of_alice.as_str(), of_alice.as_str())
    );
    assert_ne!(of_alice, of_bob);
    assert_eq!(
        (net.state(a), net.state(b)),
        (("active", ""), ("active", ""))
    );
    assert!(net.call(a).verified && net.call(b).verified);
    assert!(
        !net.nodes[b].states.contains(&"ringing-in".to_string()),
        "{:?}",
        net.nodes[b].states
    );
    // Bob's other device rang for alice's call and was told it was taken.
    assert_eq!(net.state(b2), ("ended", "answered-elsewhere"));
    net.wait(3_000);
    hangup(&bob, &of_alice);
    net.run();
    // ONE line on each side: the call that was talked in. The withdrawn one left none.
    assert_eq!(
        call_lines(&alice, &conv),
        [(
            "alice".to_string(),
            "answered".to_string(),
            "video 3".to_string()
        )]
    );
    assert_eq!(call_lines(&bob, &conv), call_lines(&alice, &conv));
}

#[test]
fn a_connection_with_somebody_in_the_middle_is_refused_at_both_ends_and_nothing_is_verified() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = pair(&world, &alice, &bob);
    let mut net = Net {
        mitm: true,
        ..Net::default()
    };
    let (a, b) = (net.open(&alice), net.open(&bob));
    net.run();
    let call = start(&alice, &conv, true);
    net.run();
    accept(&bob, &call);
    net.run();
    // The connection stood, between OTHER certificates than the two accounts signed: closed, and said why.
    assert_eq!(
        (net.state(a), net.state(b)),
        (("ended", "unverified"), ("ended", "unverified"))
    );
    for at in [a, b] {
        assert!(
            !net.nodes[at].states.contains(&"active".to_string()),
            "never active: {:?}",
            net.nodes[at].states
        );
        assert!(
            net.nodes[at].peer.on(|host| host
                .events
                .iter()
                .filter(|(name, _)| name == "call")
                .all(|(_, body)| !psio::from_pssz::<(CallInfo,)>(body).unwrap().0.verified)),
            "never said verified"
        );
    }
    assert!(
        net.ends.is_empty(),
        "both pages were told to close the connection"
    );
    // No "Call, n s" line: it was never talked in.
    assert_eq!(
        call_lines(&alice, &conv),
        [(
            "alice".to_string(),
            "no-answer".to_string(),
            "video 0".to_string()
        )]
    );
    assert_eq!(
        call_lines(&bob, &conv),
        [(
            "alice".to_string(),
            "missed".to_string(),
            "video 0".to_string()
        )]
    );

    // THE PAGE REPORTS ANOTHER CERTIFICATE OF ITS OWN than the description it handed over named (the connection
    // is not the one this device signed): refused too, and the other end is told.
    net.mitm = false;
    net.lie = Some(a);
    let call = start(&alice, &conv, false);
    net.run();
    accept(&bob, &call);
    net.run();
    assert_eq!(
        (net.state(a), net.state(b)),
        (("ended", "unverified"), ("ended", "unverified"))
    );
    assert!(!net.nodes[b].states.contains(&"active".to_string()));
}

#[test]
fn an_offer_sent_again_rings_nowhere_and_a_stranger_rings_nowhere() {
    let world = World::new();
    let (alice, bob, mallory) = (
        world.member("alice"),
        world.member("bob"),
        world.member("mallory"),
    );
    let bob2 = second_device(&world, "bob");
    let conv = pair(&world, &alice, &bob);
    bob2.open_dm("alice");
    let mut net = Net {
        no_channels: true,
        ..Net::default()
    };
    let (a, b, m, b2) = (
        net.open(&alice),
        net.open(&bob),
        net.open(&mallory),
        net.open(&bob2),
    );
    net.run();
    net.nodes[b2].open = false;
    let tape = net.tape.len();
    let call = start(&alice, &conv, false);
    net.run();
    // The offer as the introducer carried it (whole, or its parts).
    let offer: Vec<(usize, String, String, Vec<u8>)> = net.tape[tape..]
        .iter()
        .filter(|blob| blob.0 == a && blob.1 == "bob")
        .cloned()
        .collect();
    assert!(!offer.is_empty());
    hangup(&alice, &call);
    net.run();
    assert_eq!(net.state(b), ("ended", "missed"));
    let rang = bob.heard("call");
    // THE NODE (or anybody who kept it) SENDS THE SAME OFFER AGAIN: the same signed bytes. Nothing rings.
    for (from, to, instance, bytes) in &offer {
        net.deliver(*from, to, instance, bytes);
    }
    net.run();
    assert_eq!(bob.heard("call"), rang, "a copy of a signal already taken");
    // To a device that never saw it (bob's other device, whose page was closed till now), but LATER than a signal
    // is believed: the time it says is inside what alice signed.
    net.wait(FRESH_MS + 1);
    net.nodes[b2].open = true;
    for (from, to, instance, bytes) in &offer {
        net.deliver(*from, to, instance, bytes);
    }
    net.run();
    assert_eq!(bob2.heard("call"), 0, "an old offer");
    assert!(bob2.call::<_, Vec<CallInfo>>("calls", ()).is_empty());
    // (Inside that time the same device WOULD have rung: it is its age that refuses it.)

    // A STRANGER (bob never opened a conversation with mallory): mallory's call rings nowhere at bob's, and
    // mallory learns nothing: no ringing, no busy, no decline; it runs out as "nobody there".
    let strange = mallory.open_dm("bob");
    start(&mallory, &strange, true);
    net.run();
    assert_eq!(bob.heard("call"), rang);
    assert_eq!(net.state(m), ("ringing-out", ""));
    assert!(net.call(m).peers.iter().all(|peer| peer.state == "ringing"));
    net.wait(RING_MS);
    assert_eq!(net.state(m), ("ended", "unreachable"));
    let _ = CONNECT_MS;
}

#[test]
fn a_group_call_is_a_mesh_of_verified_pairs_that_members_leave_and_join() {
    let world = World::new();
    let (alice, bob, carol) = (
        world.member("alice"),
        world.member("bob"),
        world.member("carol"),
    );
    let group: String = alice.call(
        "create_group",
        (
            "trio".to_string(),
            vec!["bob".to_string(), "carol".to_string()],
            None::<OutPicture>,
        ),
    );
    world.settle(&[&alice, &bob, &carol]);
    for peer in [&bob, &carol] {
        peer.done("accept_request", (group.clone(),));
    }
    world.settle(&[&alice, &bob, &carol]);
    let mut net = Net::default();
    let (a, b, c) = (net.open(&alice), net.open(&bob), net.open(&carol));
    net.run();
    let before = transactions(&world);
    let call = start(&alice, &group, true);
    net.run();
    assert_eq!(
        (net.state(a), net.state(b), net.state(c)),
        (("ringing-out", ""), ("ringing-in", ""), ("ringing-in", ""))
    );
    assert!(net.call(b).group && net.call(a).peers.len() == 2);
    accept(&bob, &call);
    net.run();
    // Alice and bob talk; carol still rings.
    assert_eq!(
        (net.state(a), net.state(b), net.state(c)),
        (("active", ""), ("active", ""), ("ringing-in", ""))
    );
    accept(&carol, &call);
    net.run();
    // EVERY PAIR HAS A VERIFIED CONNECTION OF ITS OWN: each device is connected to the two others.
    let pairs = |net: &Net, at: usize| -> Vec<(String, bool)> {
        let mut peers: Vec<(String, bool)> = net
            .call(at)
            .peers
            .iter()
            .map(|peer| {
                (
                    peer.account.clone(),
                    peer.verified && peer.state == "active",
                )
            })
            .collect();
        peers.sort();
        peers
    };
    assert_eq!(
        pairs(&net, a),
        [("bob".to_string(), true), ("carol".to_string(), true)]
    );
    assert_eq!(
        pairs(&net, b),
        [("alice".to_string(), true), ("carol".to_string(), true)]
    );
    assert_eq!(
        pairs(&net, c),
        [("alice".to_string(), true), ("bob".to_string(), true)]
    );
    assert!(net.call(a).verified && net.call(b).verified && net.call(c).verified);
    assert_eq!(net.ends.len(), 6, "three connections, two ends each");

    // CAROL LEAVES: the other two go on.
    net.wait(5_000);
    hangup(&carol, &call);
    net.run();
    assert_eq!(net.state(c), ("ended", ""));
    assert_eq!(
        (pairs(&net, a), pairs(&net, b)),
        (
            vec![("bob".to_string(), true)],
            vec![("alice".to_string(), true)]
        )
    );
    assert_eq!((net.state(a).0, net.state(b).0), ("active", "active"));
    assert_eq!(
        call_lines(&carol, &group),
        [(
            "alice".to_string(),
            "answered".to_string(),
            "video 5".to_string()
        )]
    );
    // The conversation says a call is on that carol is not in; she joins it again, and is in the mesh at once.
    assert!(carol.info(&group).call_on && !alice.info(&group).call_on);
    let again = start(&carol, &group, false);
    assert_eq!(again, call, "the call that is on, not a new one");
    net.run();
    assert_eq!(
        pairs(&net, c),
        [("alice".to_string(), true), ("bob".to_string(), true)]
    );
    assert_eq!(
        pairs(&net, a),
        [("bob".to_string(), true), ("carol".to_string(), true)]
    );
    assert!(!carol.info(&group).call_on);

    // Everybody leaves, one after the other: the last one's call ends when the other is gone.
    net.wait(10_000);
    hangup(&alice, &call);
    net.run();
    hangup(&bob, &call);
    net.run();
    assert_eq!(
        (net.state(a), net.state(b), net.state(c)),
        (("ended", ""), ("ended", ""), ("ended", ""))
    );
    assert_eq!(
        call_lines(&alice, &group),
        [(
            "alice".to_string(),
            "answered".to_string(),
            "video 15".to_string()
        )]
    );
    assert_eq!(
        transactions(&world),
        before,
        "a group call costs no transaction either"
    );
    println!(
        "COST a group call of three with one leaving and joining: {} blobs, {} frames",
        net.blobs.len(),
        net.frames.len()
    );

    // THE CAP: a group of five cannot be called, and says why.
    for name in ["dave", "erin"] {
        world.sign_in(name);
    }
    alice.done(
        "add_members",
        (group.clone(), vec!["dave".to_string(), "erin".to_string()]),
    );
    world.settle(&[&alice, &bob, &carol]);
    let said = alice
        .try_call::<_, String>("call_start", (group.clone(), false))
        .unwrap_err();
    assert_eq!(said, "group calls are limited to 4 people");
    // And nobody can call themselves.
    let notes = alice.open_dm("alice");
    assert!(alice
        .try_call::<_, String>("call_start", (notes, false))
        .unwrap_err()
        .contains("nobody else"));
}

#[test]
fn a_call_needs_the_dock_and_ends_with_its_page() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = pair(&world, &alice, &bob);
    // The page said there is no introducer (it is not in the dock): no call can be placed, and it says so.
    alice.done("intro_state", (false,));
    let said = alice
        .try_call::<_, String>("call_start", (conv.clone(), false))
        .unwrap_err();
    assert!(said.contains("needs Chat open in the dock"), "{said}");
    let mut net = Net::default();
    let (a, b) = (net.open(&alice), net.open(&bob));
    net.run();
    let call = start(&alice, &conv, false);
    net.run();
    accept(&bob, &call);
    net.run();
    assert_eq!(net.state(b), ("active", ""));
    // ALICE'S PAGE STARTS AGAIN (a reload): its connections went with it, so the call is over, and bob is told.
    net.wait(2_000);
    alice.done("intro_state", (true,));
    net.run();
    assert_eq!((net.state(a), net.state(b)), (("ended", ""), ("ended", "")));
    assert_eq!(
        call_lines(&bob, &conv),
        [(
            "alice".to_string(),
            "answered".to_string(),
            "voice 2".to_string()
        )]
    );
    // A connection that is lost (the page says so) ends the call at both ends too.
    let call = start(&alice, &conv, false);
    net.run();
    accept(&bob, &call);
    net.run();
    let leg = net.call(b).peers[0].leg.clone();
    bob.done("call_lost", (call.clone(), leg));
    net.run();
    assert_eq!((net.state(a).0, net.state(b).0), ("ended", "ended"));
}

#[test]
fn a_page_that_starts_while_a_call_only_rings_leaves_it_ringing() {
    // (A page the dock loaded behind for a call is handed the offer as it starts, and the offer can be taken
    // before the page says that it started. Ending "the call of the page before" then declined it by nobody's press.)
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = pair(&world, &alice, &bob);
    let mut net = Net::default();
    let (a, b) = (net.open(&alice), net.open(&bob));
    net.run();
    let call = start(&alice, &conv, false);
    net.run();
    assert_eq!(
        (net.state(a).0, net.state(b).0),
        ("ringing-out", "ringing-in")
    );
    // BOB'S PAGE SAYS IT STARTED: the call rings on at both.
    bob.done("intro_state", (true,));
    net.run();
    assert_eq!(
        (net.state(a), net.state(b)),
        (("ringing-out", ""), ("ringing-in", ""))
    );
    // And it can still be answered.
    accept(&bob, &call);
    net.run();
    assert_eq!((net.state(a).0, net.state(b).0), ("active", "active"));
}

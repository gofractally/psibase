//! The direct carrier, with played pages: an in-test INTRODUCER (what
//! `dock.peer` and the node do: a blob to every instance of an account, or
//! to one) and in-test CHANNELS (what an RTCPeerConnection's data channel
//! does: frames from one end to the other, two DTLS fingerprints).

mod common;

use chat_client_plugin::api::Channel;
use chat_client_plugin::direct::ACK_MS;
use chat_core::conv;
use chat_core::schema::{self, ChatWire};
use chat_core::wire::{self, Body, Message, Text};
use common::*;
use psibase_client_plugin::message::open_envelope;
use std::collections::BTreeMap;

/// One open page: a device and the instance id the node gave its dock.
struct Node<'a> {
    peer: &'a Peer,
    instance: String,
    /// Its page is open (it takes what the introducer and the channels bring).
    open: bool,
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
    links: BTreeMap<String, Link>,
    /// Somebody is in the middle of every channel that opens now: each side sees another certificate.
    mitm: bool,
    /// Frames of these types are lost on the way.
    lose: Vec<&'static str>,
    /// Every frame that travelled: (from node, cid, type).
    frames: Vec<(usize, String, String)>,
    /// Every `mail` frame that travelled, as it was.
    mails: Vec<Vec<u8>>,
    /// Bytes each node handed to the introducer for another account, and how many blobs.
    intro_bytes: Vec<usize>,
    intro_blobs: Vec<usize>,
    /// How many of the blobs handed to the introducer were `part`s.
    intro_parts: usize,
    /// Every description a page makes is this many bytes longer (candidates, as of a machine with many interfaces).
    pad: usize,
}

/// A page's description: `what` ("offer", "answer") of a connection, and the candidates that make it long.
fn description(what: &str, cid: &str, pad: usize) -> String {
    let mut sdp = format!("{what} of {cid}");
    let mut n = 0u32;
    while sdp.len() < pad {
        // (Nothing that repeats: sealing does not make it smaller, and neither would anything on the way.)
        n = n
            .wrapping_mul(1_103_515_245)
            .wrapping_add(12_345 + sdp.len() as u32);
        sdp.push_str(&format!(
            "\r\na=candidate:{n} 1 udp {} 10.{}.{}.{} {} typ host",
            n >> 3,
            n & 255,
            (n >> 8) & 255,
            (n >> 16) & 255,
            1024 + (n >> 20)
        ));
    }
    if pad > 0 {
        sdp.truncate(pad);
    }
    sdp
}

fn fingerprint(cid: &str, node: usize) -> Vec<u8> {
    chat_core::keys::digest(cid.as_bytes(), &[node as u8]).to_vec()
}

impl<'a> Net<'a> {
    /// A page opens in the dock: the introducer is up.
    fn open(&mut self, peer: &'a Peer) -> usize {
        let at = self.nodes.len();
        self.nodes.push(Node {
            peer,
            instance: format!("{:016x}", 0xa0 + at),
            open: true,
        });
        self.intro_bytes.push(0);
        self.intro_blobs.push(0);
        peer.done("intro_state", (true,));
        at
    }

    /// The page of a node is closed, cleanly: the other ends of its channels hear it.
    fn close(&mut self, at: usize) {
        self.nodes[at].open = false;
        let cids: Vec<String> = self
            .links
            .iter()
            .filter(|(_, link)| link.offerer == at || link.answerer == Some(at))
            .map(|(cid, _)| cid.clone())
            .collect();
        for cid in cids {
            let link = self.links.remove(&cid).unwrap();
            let other = if link.offerer == at {
                link.answerer
            } else {
                Some(link.offerer)
            };
            if let Some(other) = other.filter(|other| self.nodes[*other].open) {
                self.nodes[other].peer.done("rtc_closed", (cid,));
            }
        }
    }

    /// The same device's page opens again.
    fn reopen(&mut self, at: usize) {
        self.nodes[at].open = true;
        self.nodes[at].instance = format!("{:016x}", 0xb0 + at + self.frames.len());
        self.nodes[at].peer.take_events();
        self.nodes[at].peer.done("intro_state", (true,));
    }

    /// The page of a node starts again with nobody told (a reload): its connections are gone with it, the
    /// other ends still hold theirs, and its plugin, which outlives the page, is told the introducer is there.
    fn restart(&mut self, at: usize) {
        self.links
            .retain(|_, link| link.offerer != at && link.answerer != Some(at));
        self.nodes[at].instance = format!("{:016x}", 0xc0 + at + self.frames.len());
        self.nodes[at].peer.take_events();
        self.nodes[at].peer.done("intro_state", (true,));
    }

    fn other(&self, cid: &str, at: usize) -> Option<usize> {
        let link = self.links.get(cid)?;
        let other = if link.offerer == at {
            link.answerer?
        } else {
            link.offerer
        };
        (link.open && self.nodes[other].open).then_some(other)
    }

    /// What each page does with what its plugin told it, until nothing moves. Whether anything did.
    fn step(&mut self) -> bool {
        let mut any = false;
        for at in 0..self.nodes.len() {
            if !self.nodes[at].open {
                self.nodes[at].peer.take_events();
                continue;
            }
            let user = self.nodes[at].peer.user.clone();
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
                        // (The dock passes what the schema names, sealed where it says so.)
                        assert!(
                            matches!(
                                (header.r#type.as_str(), header.sealed),
                                ("intro", true)
                                    | ("knock", false)
                                    | ("welcome", false)
                                    | ("part", false)
                            ),
                            "{}",
                            header.r#type
                        );
                        self.intro_parts += usize::from(header.r#type == "part");
                        // (Counted: what goes to ANOTHER account. The hello to one's own devices is one more blob at each start.)
                        if to != user {
                            self.intro_bytes[at] += bytes.len();
                            self.intro_blobs[at] += 1;
                        }
                        let from_instance = self.nodes[at].instance.clone();
                        for other in 0..self.nodes.len() {
                            let node = &self.nodes[other];
                            if other != at
                                && node.open
                                && node.peer.user == to
                                && (instance.is_empty() || instance == node.instance)
                            {
                                node.peer.done(
                                    "peer_in",
                                    (user.clone(), from_instance.clone(), bytes.clone()),
                                );
                            }
                        }
                        any = true;
                    }
                    "rtc_offer" => {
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
                        self.nodes[at].peer.done(
                            "rtc_local",
                            (cid.clone(), description("offer", &cid, self.pad)),
                        );
                        any = true;
                    }
                    "rtc_answer" => {
                        let (cid, _account, _device, sdp): (String, String, String, String) =
                            psio::from_pssz(&body).unwrap();
                        assert_eq!(
                            sdp,
                            description("offer", &cid, self.pad),
                            "the whole description, as it was made"
                        );
                        // (An offer of a page that is gone meanwhile is answered all the same: nobody takes the answer.)
                        let Some(link) = self.links.get_mut(&cid) else {
                            continue;
                        };
                        link.answerer = Some(at);
                        self.nodes[at].peer.done(
                            "rtc_local",
                            (cid.clone(), description("answer", &cid, self.pad)),
                        );
                        any = true;
                    }
                    "rtc_accept" => {
                        let (cid, sdp): (String, String) = psio::from_pssz(&body).unwrap();
                        assert_eq!(
                            sdp,
                            description("answer", &cid, self.pad),
                            "the whole description, as it was made"
                        );
                        let Some(link) = self.links.get_mut(&cid) else {
                            continue;
                        };
                        link.open = true;
                        let (a, b) = (link.offerer, link.answerer.unwrap());
                        // Each page reads the two fingerprints from the descriptions it applied. With somebody
                        // in the middle, each side's "remote" certificate is the middle's.
                        let (seen_by_a, seen_by_b) = if self.mitm {
                            (fingerprint(&cid, 98), fingerprint(&cid, 99))
                        } else {
                            (fingerprint(&cid, b), fingerprint(&cid, a))
                        };
                        self.nodes[a]
                            .peer
                            .done("rtc_open", (cid.clone(), fingerprint(&cid, a), seen_by_a));
                        self.nodes[b]
                            .peer
                            .done("rtc_open", (cid.clone(), fingerprint(&cid, b), seen_by_b));
                        any = true;
                    }
                    "rtc_send" => {
                        let (cid, bytes): (String, Vec<u8>) = psio::from_pssz(&body).unwrap();
                        assert!(bytes.len() <= wire::MAX_FRAME, "a frame is at most 16 KiB");
                        let kind = open_envelope(&bytes).unwrap().r#type;
                        self.frames.push((at, cid.clone(), kind.clone()));
                        if kind == "mail" {
                            self.mails.push(bytes.clone());
                        }
                        if self.lose.contains(&kind.as_str()) {
                            continue;
                        }
                        if let Some(other) = self.other(&cid, at) {
                            self.nodes[other].peer.done("rtc_frame", (cid, bytes));
                            any = true;
                        }
                    }
                    "rtc_close" => {
                        let (cid,): (String,) = psio::from_pssz(&body).unwrap();
                        if let Some(link) = self.links.remove(&cid) {
                            let other = if link.offerer == at {
                                link.answerer
                            } else {
                                Some(link.offerer)
                            };
                            if let Some(other) = other.filter(|other| self.nodes[*other].open) {
                                self.nodes[other].peer.done("rtc_closed", (cid,));
                            }
                            any = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        any
    }

    /// The pages and the channels only: no chain event is delivered, no page calls `sync`.
    fn run(&mut self) {
        for _ in 0..10_000 {
            if !self.step() {
                return;
            }
        }
        panic!("the pages never came to rest");
    }

    /// Everything: the pages, the chain's events, each page's `sync`.
    fn settle(&mut self, world: &World) {
        for _ in 0..200 {
            let mut any = self.step();
            for node in self.nodes.iter().filter(|node| node.open) {
                any |= node.peer.on(|host| {
                    let pumped = host.pump();
                    host.page() || pumped
                });
            }
            if !any {
                return;
            }
        }
        panic!("the devices never came to rest");
    }

    fn sent(&self, kind: &str) -> usize {
        self.frames.iter().filter(|(_, _, of)| of == kind).count()
    }
}

fn channels(peer: &Peer) -> Vec<Channel> {
    peer.call("channels", ())
}
fn verified(peer: &Peer, with: &str) -> usize {
    channels(peer)
        .into_iter()
        .filter(|channel| channel.verified && channel.account == with)
        .count()
}
fn transactions(world: &World) -> usize {
    world.chain(|chain| chain.applied.len())
}
fn typings(peer: &Peer) -> Vec<(String, String, bool)> {
    peer.on(|host| {
        host.events
            .iter()
            .filter(|(name, _)| name == "typing")
            .map(|(_, body)| psio::from_pssz::<(String, String, bool)>(body).unwrap())
            .collect()
    })
}
/// A text of `from` for `to`, sealed and in its envelope, made outside any device.
fn mail_of(from: &str, to: &str, text: &str, id: u8) -> Vec<u8> {
    mail_at(from, to, text, id, T0)
}
/// Where every played device's clock starts.
const T0: u64 = 1_700_000_000_000;
/// The same, saying it was sent at `sent_ms`.
fn mail_at(from: &str, to: &str, text: &str, id: u8, sent_ms: u64) -> Vec<u8> {
    let message = Message {
        id: [id; 16],
        conv: conv::dm(account(from), account(to)),
        sent_ms,
        body: Body::Text(Text {
            text: text.to_string(),
            ..Text::default()
        }),
    };
    let sealed = vault::seal(&who(from), &[who(to).pin()], &message, &[id; 64]).unwrap();
    schema::pack(&ChatWire::Mail(sealed)).unwrap()
}

/// alice and bob, who know each other, each with a page open in the dock, and a verified channel between them.
fn connected<'a>(world: &World, net: &mut Net<'a>, alice: &'a Peer, bob: &'a Peer) -> String {
    let conv = alice.open_dm("bob");
    assert_eq!(bob.open_dm("alice"), conv);
    world.settle(&[alice, bob]);
    net.open(alice);
    net.open(bob);
    // Opening the conversation is what asks for a channel.
    alice.info(&conv);
    net.run();
    assert_eq!((verified(alice, "bob"), verified(bob, "alice")), (1, 1));
    conv
}

#[test]
fn two_accounts_that_know_each_other_get_a_verified_channel_with_no_transaction() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    assert_eq!(alice.status().introducer, "none");
    let mut net = Net::default();
    net.open(&alice);
    net.open(&bob);
    assert_eq!(
        (alice.status().introducer.as_str(), alice.info(&conv).direct),
        ("provider", false)
    );
    let before = transactions(&world);
    net.run();

    let (hers, his) = (channels(&alice), channels(&bob));
    assert_eq!((hers.len(), his.len()), (1, 1));
    assert!(hers[0].verified && his[0].verified && !hers[0].own);
    assert_eq!(
        (
            hers[0].account.as_str(),
            his[0].account.as_str(),
            hers[0].cid == his[0].cid,
            hers[0].via.as_str()
        ),
        ("bob", "alice", true, "provider")
    );
    // Each names the OTHER's device: the one its hello proved.
    assert_eq!(
        (hers[0].device.clone(), his[0].device.clone()),
        (bob.status().device, alice.status().device)
    );
    assert!(alice.info(&conv).direct && bob.info(&conv).direct);
    assert!(alice.conv(&conv).unwrap().online && bob.conv(&conv).unwrap().online);
    // ZERO TRANSACTIONS, and nothing pending that would make one.
    assert_eq!(transactions(&world), before);
    assert_eq!(alice.status().pending + bob.status().pending, 0);
    assert!(world.chain(|chain| chain.refused.is_empty() && chain.mails.is_empty()));
    // What went through the introducer: a hello, at most a hello back, an offer, an answer; each sealed.
    let (blobs, bytes): (usize, usize) =
        (net.intro_blobs.iter().sum(), net.intro_bytes.iter().sum());
    assert!((3..=4).contains(&blobs), "{blobs} blobs");
    assert_eq!(
        bytes as u32,
        hers[0].intro_out + his[0].intro_out,
        "each side counts what it sent"
    );
    assert_eq!(
        hers[0].intro_out + hers[0].intro_in,
        his[0].intro_out + his[0].intro_in
    );
    println!("introducer: {blobs} blobs, {bytes} bytes for one connection (played descriptions of ~20 bytes)");
    // On the channel before it was verified: a hello and a proof each way, and nothing else.
    assert_eq!(
        (net.sent("hello"), net.sent("proof"), net.frames.len()),
        (2, 2, 4)
    );
}

#[test]
fn somebody_in_the_middle_is_refused_because_the_fingerprints_do_not_match() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    let mut net = Net {
        mitm: true,
        ..Net::default()
    };
    net.open(&alice);
    net.open(&bob);
    alice.info(&conv);
    net.run();
    // Each sent its hello; neither answered a proof; the connections are gone.
    assert_eq!((net.sent("hello"), net.sent("proof")), (2, 0));
    assert_eq!((channels(&alice), channels(&bob)), (vec![], vec![]));
    assert!(!alice.info(&conv).direct);
    // What is sent goes by the mailbox.
    let id = alice.send(&conv, "by the chain");
    assert_eq!(alice.line(&conv, &id).state, "sent");
    assert_eq!(net.sent("mail"), 0);
}

#[test]
fn a_hello_signed_with_another_key_is_refused_and_nothing_is_taken_before_the_proof() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let _mallory = world.member("mallory");
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    let mut net = Net {
        lose: vec!["hello", "proof"],
        ..Net::default()
    };
    let a = net.open(&alice);
    net.open(&bob);
    alice.info(&conv);
    net.run();
    // The channel is open and each side's hello was lost: both wait for the other's.
    let cid = channels(&alice)[0].cid.clone();
    assert!(!channels(&alice)[0].verified);
    let link = &net.links[&cid];
    let b = if link.offerer == a {
        link.answerer.unwrap()
    } else {
        link.offerer
    };
    let (fp_alice, fp_bob) = (
        <[u8; 32]>::try_from(fingerprint(&cid, a)).unwrap(),
        <[u8; 32]>::try_from(fingerprint(&cid, b)).unwrap(),
    );
    let bob_device =
        <[u8; 16]>::try_from(psio::hex::from_hex(&bob.status().device).unwrap()).unwrap();

    // BEFORE THE PROOF NOTHING BUT THE HANDSHAKE IS TAKEN: real mail of bob's, typing, an ack.
    let mail = mail_of("bob", "alice", "too early", 7);
    alice.done("rtc_frame", (cid.clone(), mail.clone()));
    alice.done(
        "rtc_frame",
        (
            cid.clone(),
            schema::pack(&ChatWire::Typing(wire::Typing {
                conv: [0; 16],
                on: true,
            }))
            .unwrap(),
        ),
    );
    assert_eq!(
        (alice.texts(&conv), typings(&alice).len()),
        (Vec::<String>::new(), 0)
    );

    // A HELLO WITH THE RIGHT FINGERPRINTS AND BOB'S DEVICE, SIGNED BY MALLORY'S KEY (said to be bob's): refused.
    let forged = vault::make_hello(
        &who("mallory").claiming(account("bob"), 1),
        bob_device,
        [5; 32],
        fp_bob,
        fp_alice,
    );
    alice.done(
        "rtc_frame",
        (cid.clone(), schema::pack(&ChatWire::Hello(forged)).unwrap()),
    );
    assert_eq!(channels(&alice), vec![], "the connection is closed");
    assert!(alice
        .take_events()
        .iter()
        .any(|(event, _)| event == "rtc_close"));
    // And mail on that connection afterwards is mail on no connection.
    alice.done("rtc_frame", (cid.clone(), mail));
    assert_eq!(alice.texts(&conv), Vec::<String>::new());
}

#[test]
fn a_message_over_a_channel_is_delivered_and_read_with_no_transaction_on_either_side() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let mut net = Net::default();
    let conv = connected(&world, &mut net, &alice, &bob);
    let before = transactions(&world);

    let id = alice.send(&conv, "hello over the channel");
    assert_eq!(alice.line(&conv, &id).state, "sending");
    net.run();
    // Bob has it; his device said so on the channel; alice's line is delivered.
    assert_eq!(bob.texts(&conv), ["hello over the channel"]);
    assert_eq!(bob.conv(&conv).unwrap().unread, 1);
    assert_eq!(alice.line(&conv, &id).state, "delivered");
    assert_eq!((net.sent("mail"), net.sent("ack")), (1, 1));

    // Bob reads: the receipt is mail on the channel (acknowledged like any), and alice's line is read.
    bob.mark_read(&conv);
    net.run();
    assert_eq!(alice.line(&conv, &id).state, "read");
    assert_eq!(bob.conv(&conv).unwrap().unread, 0);
    assert_eq!((net.sent("mail"), net.sent("ack")), (2, 2));

    // And back, with a reaction.
    let reply = bob.send(&conv, "hello back");
    bob.react(&conv, &id, "+1", true);
    net.run();
    assert_eq!(alice.texts(&conv), ["hello over the channel", "hello back"]);
    assert_eq!(bob.line(&conv, &reply).state, "delivered");
    assert_eq!(alice.line(&conv, &id).reactions[0].by, ["bob"]);

    // NOT ONE TRANSACTION, by anybody, and nothing owed that would make one: no mail on the chain, no ack, no receipt.
    world.settle(&[&alice, &bob]);
    net.settle(&world);
    assert_eq!(transactions(&world), before);
    assert_eq!(alice.status().pending + bob.status().pending, 0);
    assert!(world.chain(|chain| chain.mails.is_empty() && chain.refused.is_empty()));
    // Ten seconds later nothing falls back: everything was acknowledged.
    alice.wait(ACK_MS + 1);
    bob.wait(ACK_MS + 1);
    net.settle(&world);
    assert_eq!(transactions(&world), before);
}

#[test]
fn with_no_ack_in_ten_seconds_the_same_envelope_goes_by_the_mailbox_and_a_copy_is_dropped() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let mut net = Net::default();
    let conv = connected(&world, &mut net, &alice, &bob);
    let before = transactions(&world);

    // The acknowledgement is lost: bob HAS the message, alice does not know.
    net.lose = vec!["ack"];
    let id = alice.send(&conv, "did you get this");
    net.run();
    assert_eq!(bob.texts(&conv), ["did you get this"]);
    assert_eq!(alice.line(&conv, &id).state, "sending");
    assert_eq!(transactions(&world), before);
    // Nine seconds: still waiting. Ten: the page is asked to sync, and the SAME envelope is mailed.
    alice.wait(ACK_MS - 1_000);
    assert_eq!((alice.status().pending, transactions(&world)), (0, before));
    alice.wait(1_001);
    assert_eq!(alice.status().pending, 1);
    assert!(
        world.chain(|chain| chain.refused.is_empty()),
        "the timer itself asked for no transaction"
    );
    net.lose.clear();
    net.settle(&world);
    assert_eq!(alice.applied().last().unwrap(), &["send"]);
    assert_ne!(alice.line(&conv, &id).state, "sending");
    // Bob drops the second copy by its id (and acknowledges the chain's row): one line.
    assert_eq!(bob.texts(&conv), ["did you get this"]);
    assert!(world.chain(|chain| chain.mails.is_empty()));

    // A PAGE THAT IS GONE WITHOUT A WORD: the frames go nowhere, and ten seconds later the mailbox has it.
    let b = net
        .nodes
        .iter()
        .position(|node| node.peer.user == "bob")
        .unwrap();
    net.nodes[b].open = false;
    let second = alice.send(&conv, "are you there");
    net.run();
    alice.wait(ACK_MS + 1);
    net.settle(&world);
    assert_eq!(alice.line(&conv, &second).state, "sent");
    assert_eq!(world.chain(|chain| chain.inbox("bob").len()), 1);
    // He comes back and has it once.
    net.nodes[b].open = true;
    world.settle(&[&bob]);
    assert_eq!(bob.texts(&conv), ["did you get this", "are you there"]);
}

#[test]
fn a_channel_that_closes_sends_what_was_on_its_way_by_the_mailbox_at_once() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let mut net = Net::default();
    let conv = connected(&world, &mut net, &alice, &bob);
    net.lose = vec!["mail"];
    let id = alice.send(&conv, "lost with the channel");
    net.run();
    let b = net
        .nodes
        .iter()
        .position(|node| node.peer.user == "bob")
        .unwrap();
    net.close(b);
    assert!(!alice.info(&conv).direct);
    assert_eq!(alice.status().pending, 1);
    world.settle(&[&alice]);
    assert_eq!(alice.line(&conv, &id).state, "sent");
    assert_eq!(world.chain(|chain| chain.inbox("bob").len()), 1);
    // The next one goes by the mailbox from the start: one transaction.
    let before = alice.transactions();
    let next = alice.send(&conv, "by the chain");
    assert_eq!(
        (
            alice.line(&conv, &next).state.as_str(),
            alice.transactions() - before
        ),
        ("sent", 1)
    );
}

#[test]
fn a_message_too_large_for_the_mailbox_waits_and_goes_in_parts_when_a_channel_is_verified() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    let picture: Vec<u8> = (0..100_000u32).map(|n| (n * 31 % 251) as u8).collect();
    let before = transactions(&world);
    let id = alice.send_with(
        &conv,
        "a picture",
        None,
        vec![OutAttachment {
            name: "p.png".into(),
            mime: "image/png".into(),
            bytes: picture.clone(),
        }],
    );
    let line = alice.line(&conv, &id);
    assert_eq!(line.state, "waiting");
    assert!(line.note.contains("direct connection"), "{}", line.note);
    assert!(alice.conv(&conv).unwrap().waiting);
    assert_eq!(transactions(&world), before);

    let mut net = Net::default();
    net.open(&alice);
    net.open(&bob);
    alice.info(&conv);
    net.run();
    // It went as parts of at most 16 KiB, bob put it together, and said so.
    assert!(net.sent("part") >= 7, "{} parts", net.sent("part"));
    assert_eq!(net.sent("mail"), 0);
    assert_eq!(alice.line(&conv, &id).state, "delivered");
    assert!(!alice.conv(&conv).unwrap().waiting);
    let got = &bob.lines(&conv)[0];
    assert_eq!(
        (got.text.as_str(), got.attachments[0].size),
        ("a picture", 100_000)
    );
    let bytes: Vec<u8> = bob.call("attachment", (conv.clone(), got.id.clone(), 0u32));
    assert_eq!(bytes, picture);
    assert_eq!(transactions(&world), before, "not one transaction");

    // With the acknowledgement lost it cannot go by the mailbox: it waits for a channel again.
    net.lose = vec!["ack"];
    let again = alice.send_with(
        &conv,
        "another",
        None,
        vec![OutAttachment {
            name: "q.png".into(),
            mime: "image/png".into(),
            bytes: picture,
        }],
    );
    net.run();
    alice.wait(ACK_MS + 1);
    assert_eq!(alice.line(&conv, &again).state, "waiting");
    assert_eq!((alice.status().pending, transactions(&world)), (0, before));
}

#[test]
fn typing_is_said_over_the_channel_to_a_member_of_the_conversation_only() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let mut net = Net::default();
    let conv = connected(&world, &mut net, &alice, &bob);
    alice.done("typing", (conv.clone(), true));
    alice.done("typing", (conv.clone(), false));
    net.run();
    assert_eq!(
        typings(&bob),
        [
            (conv.clone(), "alice".to_string(), true),
            (conv.clone(), "alice".to_string(), false)
        ]
    );
    // A conversation bob is not in with alice: his page is told nothing.
    let cid = channels(&bob)[0].cid.clone();
    bob.done(
        "rtc_frame",
        (
            cid,
            schema::pack(&ChatWire::Typing(wire::Typing {
                conv: [9; 16],
                on: true,
            }))
            .unwrap(),
        ),
    );
    assert_eq!(typings(&bob).len(), 2);
}

#[test]
fn an_introduction_from_a_stranger_or_with_another_signer_is_ignored() {
    let world = World::new();
    let (alice, bob, mallory) = (
        world.member("alice"),
        world.member("bob"),
        world.member("mallory"),
    );
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    // Mallory opened a conversation with alice; alice never did with mallory.
    let theirs = mallory.open_dm("alice");
    let mut net = Net::default();
    net.open(&alice);
    net.open(&mallory);
    alice.take_events();
    mallory.info(&theirs);
    // Mallory's hello reaches alice's page, sealed to alice and truly signed by mallory.
    let hello = mallory
        .take_events()
        .into_iter()
        .find(|(event, _)| event == "peer_send")
        .map(|(_, body)| {
            psio::from_pssz::<(String, String, Vec<u8>)>(&body)
                .unwrap()
                .2
        })
        .expect("a hello");
    alice.done(
        "peer_in",
        (
            "mallory".to_string(),
            "00000000000000c1".to_string(),
            hello.clone(),
        ),
    );
    // ALICE DOES NOT KNOW MALLORY: nothing is answered, nothing is offered, no connection is made.
    assert!(alice
        .take_events()
        .iter()
        .all(|(event, _)| event != "peer_send" && event != "rtc_offer"));
    assert_eq!(channels(&alice), vec![]);
    // THE SAME BYTES SAID TO BE FROM BOB (whom alice knows): the signer is not bob. Dropped.
    alice.done(
        "peer_in",
        ("bob".to_string(), "00000000000000c2".to_string(), hello),
    );
    assert!(alice
        .take_events()
        .iter()
        .all(|(event, _)| event != "peer_send" && event != "rtc_offer"));
    // A type that does not ride the introducer, and what is no envelope.
    alice.done(
        "peer_in",
        (
            "bob".to_string(),
            "00000000000000c2".to_string(),
            mail_of("bob", "alice", "not by this door", 3),
        ),
    );
    alice.done(
        "peer_in",
        (
            "bob".to_string(),
            "00000000000000c2".to_string(),
            b"junk".to_vec(),
        ),
    );
    assert_eq!(
        (alice.texts(&conv), channels(&alice)),
        (Vec::<String>::new(), vec![])
    );
    // Once alice accepts mallory (she opens the conversation), a hello is answered.
    alice.open_dm("mallory");
    mallory.wait(chat_client_plugin::direct::HELLO_EVERY_MS);
    mallory.info(&theirs);
    net.run();
    assert_eq!(verified(&alice, "mallory"), 1);
}

#[test]
fn where_there_is_no_introducer_the_chains_signal_introduces_and_each_step_is_a_transaction() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    // Neither page is in the dock.
    alice.done("intro_state", (false,));
    bob.done("intro_state", (false,));
    assert_eq!(alice.status().introducer, "chain");
    let mut net = Net::default();
    net.nodes.push(Node {
        peer: &alice,
        instance: String::new(),
        open: true,
    });
    net.nodes.push(Node {
        peer: &bob,
        instance: String::new(),
        open: true,
    });
    net.intro_bytes = vec![0, 0];
    net.intro_blobs = vec![0, 0];
    let before = (alice.transactions(), bob.transactions());

    // OPENING A CONVERSATION COSTS NOTHING: no hello is signalled for that.
    alice.info(&conv);
    net.settle(&world);
    assert_eq!(
        (
            alice.transactions(),
            bob.transactions(),
            alice.status().pending
        ),
        (before.0, before.1, 0)
    );

    // A message is sent: the hello rides in ITS transaction.
    let id = alice.send(&conv, "first, by the mailbox");
    assert_eq!(alice.applied().last().unwrap(), &["signal", "send"]);
    net.settle(&world);
    assert_eq!((verified(&alice, "bob"), verified(&bob, "alice")), (1, 1));
    assert_eq!(channels(&alice)[0].via, "chain");
    assert_eq!(net.intro_blobs, [0, 0], "nothing went through the dock");
    let signals = |user: &str| {
        world.chain(|chain| {
            chain
                .applied_by(user)
                .iter()
                .flatten()
                .filter(|method| *method == "signal")
                .count()
        })
    };
    let (hers, his) = (signals("alice"), signals("bob"));
    // A hello, at most a hello back, an offer, an answer: three or four signals, each in a transaction.
    assert!((3..=4).contains(&(hers + his)), "{hers} + {his} signals");
    println!("chain fallback: {} signal action(s) by alice, {} by bob; transactions: alice {}, bob {} (the first message and its receipts included)", hers, his, alice.transactions() - before.0, bob.transactions() - before.1);
    assert_eq!(bob.texts(&conv), ["first, by the mailbox"]);
    assert_ne!(alice.line(&conv, &id).state, "sending");

    // From here on the channel carries: no transaction.
    let quiet = transactions(&world);
    let next = alice.send(&conv, "second, direct");
    net.settle(&world);
    assert_eq!(
        (
            alice.line(&conv, &next).state.as_str(),
            transactions(&world)
        ),
        ("delivered", quiet)
    );
}

// ------------------------------------------------ two devices of one account

fn sorted(mut texts: Vec<String>) -> Vec<String> {
    texts.sort();
    texts
}
fn seen_at(peer: &Peer, conv: &str, id: &str) -> u64 {
    peer.call("seen_at", (conv.to_string(), id.to_string()))
}
fn draft(peer: &Peer, conv: &str, text: &str) {
    peer.done("set_draft", (conv.to_string(), text.to_string()))
}
/// A second device of `user`: the same passkey (so the same vault), nothing kept.
fn second_device(world: &World, user: &str) -> Peer {
    let peer = Peer::start(
        &world.chain,
        user,
        psibase_client_plugin::store::Store::default(),
    );
    assert_eq!(
        peer.open().keys,
        "ready",
        "the same passkey: the account's keys are this device's too"
    );
    peer
}

#[test]
fn two_devices_of_one_account_converge_both_ways_and_stay_equal_with_no_transaction() {
    let world = World::new();
    let (alice, bob, carol) = (
        world.member("alice"),
        world.member("bob"),
        world.member("carol"),
    );
    // ---- what the first device has: a conversation of two (both directions, read, one deleted, a draft) ...
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    let one = alice.send(&conv, "one");
    world.settle(&[&alice, &bob]);
    let two = bob.send(&conv, "two");
    bob.send(&conv, "three");
    world.settle(&[&alice, &bob]);
    alice.mark_read(&conv);
    let deleted = alice.send(&conv, "to be deleted");
    world.settle(&[&alice, &bob]);
    alice.done("delete_for_me", (conv.clone(), deleted.clone()));
    draft(&alice, &conv, "half a thought");
    // ... a group and its log (made, renamed), with a message of hers and one of bob's ...
    let group: String = alice.call(
        "create_group",
        (
            "trio".to_string(),
            vec!["bob".to_string(), "carol".to_string()],
            None::<chat_client_plugin::api::OutPicture>,
        ),
    );
    alice.done("rename_group", (group.clone(), "the trio".to_string()));
    alice.send(&group, "in the group");
    world.settle(&[&alice, &bob, &carol]);
    bob.send(&group, "bob in the group");
    world.settle(&[&alice, &bob, &carol]);
    // ... notes to herself (never on the chain), and a request from somebody she does not know, unread.
    let notes = alice.open_dm("alice");
    alice.send(&notes, "a note");
    let dave = world.member("dave");
    let request = dave.open_dm("alice");
    dave.send(&request, "you do not know me");
    world.settle(&[&alice, &bob, &carol, &dave]);
    assert_eq!(
        (
            alice.conv(&request).unwrap().request,
            alice.conv(&request).unwrap().unread,
            alice.conv(&group).unwrap().unread
        ),
        (true, 1, 1)
    );

    // ---- THE SECOND DEVICE: the same keys, an empty store, and something only it has.
    let alice2 = second_device(&world, "alice");
    world.settle(&[&alice2]);
    assert_eq!(
        alice2.convs().len(),
        0,
        "the chain's mailbox kept nothing for it"
    );
    let notes2 = alice2.open_dm("alice");
    assert_eq!(notes2, notes);
    alice2.send(&notes2, "written on the second device");
    draft(&alice2, &notes2, "a draft of the second device");

    let before = transactions(&world);
    let mut net = Net::default();
    net.open(&alice);
    net.open(&alice2);
    net.run();
    assert_eq!(
        (verified(&alice, "alice"), verified(&alice2, "alice")),
        (1, 1)
    );
    assert!(channels(&alice)[0].own);

    // THE SAME CONVERSATIONS, each with the same lines.
    assert_eq!(
        sorted(alice2.convs().into_iter().map(|line| line.conv).collect()),
        sorted(alice.convs().into_iter().map(|line| line.conv).collect())
    );
    assert_eq!(alice2.texts(&conv), ["one", "two", "three"]);
    assert_eq!(alice2.texts(&conv), alice.texts(&conv));
    assert_eq!(alice2.texts(&group), ["in the group", "bob in the group"]);
    assert_eq!(
        sorted(alice2.texts(&notes)),
        ["a note", "written on the second device"]
    );
    assert_eq!(sorted(alice.texts(&notes)), sorted(alice2.texts(&notes)));
    // Whose they are, and who they went to.
    let line = alice2.line(&conv, &one);
    assert!(line.mine && line.from == "alice");
    assert!(!alice2.line(&conv, &two).mine);
    // THE GROUP AND ITS LOG: members, name, admin, and the lines the log makes.
    let (hers, theirs) = (alice.info(&group), alice2.info(&group));
    assert_eq!(
        (
            theirs.title.as_str(),
            theirs.admin.as_deref(),
            theirs.members.len()
        ),
        ("the trio", Some("alice"), 3)
    );
    assert_eq!(
        theirs
            .members
            .iter()
            .map(|m| m.account.clone())
            .collect::<Vec<_>>(),
        hers.members
            .iter()
            .map(|m| m.account.clone())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        alice2
            .lines(&group)
            .iter()
            .filter(|line| line.kind == "group")
            .map(|line| line.note.clone())
            .collect::<Vec<_>>(),
        ["created", "renamed"]
    );
    // WHAT WAS READ IS READ (with the time it was), what was not is not; the request is still a request.
    assert_eq!(
        (
            alice2.conv(&conv).unwrap().unread,
            alice2.conv(&group).unwrap().unread
        ),
        (0, 1)
    );
    assert_eq!(seen_at(&alice2, &conv, &two), seen_at(&alice, &conv, &two));
    assert_ne!(seen_at(&alice2, &conv, &two), 0);
    let asked = alice2.conv(&request).unwrap();
    assert_eq!((asked.request, asked.unread), (true, 1));
    assert!(!alice2.conv(&conv).unwrap().request && !alice2.conv(&group).unwrap().request);
    // THE DRAFTS, both ways. THE DELETION: the message is on neither.
    assert_eq!(
        (
            alice2.info(&conv).draft.as_str(),
            alice.info(&notes).draft.as_str()
        ),
        ("half a thought", "a draft of the second device")
    );
    assert!(!alice2.texts(&conv).contains(&"to be deleted".to_string()));
    // By the calls of the schema, over the channel, and NOT ONE TRANSACTION.
    assert!(
        net.sent("summary") > 0
            && net.sent("have") > 0
            && net.sent("want") > 0
            && net.sent("fetched") > 0
            && net.sent("state") > 0
    );
    assert_eq!(transactions(&world), before);
    assert_eq!(alice.status().pending + alice2.status().pending, 0);

    // ---- AND THEY STAY EQUAL, as things happen.
    // What the second device sends is on the first (and at bob's, by the mailbox).
    let from_two = alice2.send(&conv, "sent from the second device");
    net.run();
    assert!(alice.line(&conv, &from_two).mine);
    world.settle(&[&bob]);
    // (Where it stands in bob's thread is the time it was sent by its sender's clock, not the order it came in.)
    assert!(bob
        .texts(&conv)
        .contains(&"sent from the second device".to_string()));
    // What bob sends reaches the first device from the chain, and the second from the first, over their channel.
    bob.send(&conv, "bob again");
    world.settle(&[&alice]);
    net.run();
    assert!(alice2.texts(&conv).contains(&"bob again".to_string()));
    assert_eq!(
        alice2.texts(&conv),
        alice.texts(&conv),
        "and in the same order on both"
    );
    assert_eq!(
        (
            alice.conv(&conv).unwrap().unread,
            alice2.conv(&conv).unwrap().unread
        ),
        (1, 1)
    );
    // Read on the second: read on the first. A draft, a deletion, an accepted request: on both.
    alice2.mark_read(&conv);
    draft(&alice, &conv, "typed on the first");
    alice.done("delete_for_me", (conv.clone(), one.clone()));
    alice2.done("accept_request", (request.clone(),));
    net.run();
    assert_eq!(alice.conv(&conv).unwrap().unread, 0);
    assert_eq!(alice2.info(&conv).draft, "typed on the first");
    // Emptied on the second: empty on the first.
    draft(&alice2, &conv, "");
    net.run();
    assert_eq!(
        (
            alice.info(&conv).draft.as_str(),
            alice2.info(&conv).draft.as_str()
        ),
        ("", "")
    );
    assert!(
        !alice2.texts(&conv).contains(&"one".to_string())
            && !alice.texts(&conv).contains(&"one".to_string())
    );
    assert!(!alice.conv(&request).unwrap().request);
    assert_eq!(alice.texts(&conv), alice2.texts(&conv));
}

#[test]
fn a_channel_between_two_devices_that_drops_loses_nothing() {
    let world = World::new();
    let alice = world.member("alice");
    let bob = world.member("bob");
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    let notes = alice.open_dm("alice");
    alice.send(&notes, "before");
    let alice2 = second_device(&world, "alice");
    let mut net = Net::default();
    let first = net.open(&alice);
    let second = net.open(&alice2);
    net.run();
    assert_eq!(alice2.texts(&notes), ["before"]);

    // The second device's page closes. Both go on writing.
    net.close(second);
    assert_eq!(verified(&alice, "alice"), 0);
    alice.send(&notes, "while apart, on the first");
    alice.send(&conv, "to bob, while apart");
    draft(&alice, &conv, "a draft while apart");
    alice2.send(&notes, "while apart, on the second");
    net.run();
    assert_eq!(
        alice2.texts(&notes),
        ["before", "while apart, on the second"]
    );

    // It opens again: each asks the other, and both have everything.
    net.reopen(second);
    net.run();
    assert_eq!(
        (verified(&alice, "alice"), verified(&alice2, "alice")),
        (1, 1)
    );
    let all = [
        "before",
        "while apart, on the first",
        "while apart, on the second",
    ];
    assert_eq!(
        (sorted(alice.texts(&notes)), sorted(alice2.texts(&notes))),
        (
            all.map(String::from).to_vec(),
            all.map(String::from).to_vec()
        )
    );
    assert_eq!(alice2.texts(&conv), ["to bob, while apart"]);
    assert_eq!(alice2.info(&conv).draft, "a draft while apart");
    // The first device's page starting again does the same (it says hello to its own account at start).
    net.close(first);
    alice2.send(&notes, "once more");
    net.reopen(first);
    net.run();
    assert_eq!(sorted(alice.texts(&notes)).len(), 4);
    // Asking again when nothing differs moves no message: only summaries and empty lists.
    let (mails, parts) = (net.sent("mail"), net.sent("part"));
    net.close(second);
    net.reopen(second);
    net.run();
    assert_eq!((net.sent("mail"), net.sent("part")), (mails, parts));
}

#[test]
fn a_page_that_starts_again_at_any_moment_of_connecting_or_reconciling_is_connected_again_at_once()
{
    // (A reload tells nobody: the other device still holds a connection, verified or half made, to a page
    // that is gone. The hello the new page says to everybody is what replaces it, at whatever stage it was.)
    for (steps, which) in (0..14).flat_map(|steps| [(steps, 0), (steps, 1)]) {
        let world = World::new();
        let alice = world.member("alice");
        let notes = alice.open_dm("alice");
        alice.send(&notes, "before");
        let alice2 = second_device(&world, "alice");
        let mut net = Net::default();
        let first = net.open(&alice);
        let second = net.open(&alice2);
        for _ in 0..steps {
            net.step();
        }
        net.restart([first, second][which]);
        net.run();
        assert_eq!(
            (verified(&alice, "alice"), verified(&alice2, "alice")),
            (1, 1),
            "restarted device {which} after {steps} steps"
        );
        assert_eq!(
            (channels(&alice).len(), channels(&alice2).len()),
            (1, 1),
            "restarted device {which} after {steps} steps"
        );
        assert_eq!(
            alice2.texts(&notes),
            ["before"],
            "restarted device {which} after {steps} steps"
        );
    }
}

#[test]
fn the_earliest_time_a_message_was_read_holds_on_every_device() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    let alice2 = second_device(&world, "alice");
    alice2.open_dm("bob");
    let id = bob.send(&conv, "read me");
    // Both devices have it from the chain, unread, and are not connected.
    world.settle(&[&alice, &alice2]);
    assert_eq!(
        (
            alice.conv(&conv).unwrap().unread,
            alice2.conv(&conv).unwrap().unread
        ),
        (1, 1)
    );
    assert_eq!(seen_at(&alice, &conv, &id), 0);
    // The second device's clock is a minute ahead, and it reads FIRST in the order things happen here: its
    // entry is stamped first. The first device then reads, at a time a minute EARLIER.
    alice2.wait(60_000);
    alice2.mark_read(&conv);
    alice.mark_read(&conv);
    let (early, late) = (seen_at(&alice, &conv, &id), seen_at(&alice2, &conv, &id));
    assert!(early != 0 && late >= early + 50_000, "{early} {late}");
    // Connected: BOTH hold the earlier time, whichever was written or merged last.
    let mut net = Net::default();
    net.open(&alice);
    let second = net.open(&alice2);
    net.run();
    assert_eq!(
        (seen_at(&alice, &conv, &id), seen_at(&alice2, &conv, &id)),
        (early, early)
    );
    // Reading again later changes nothing, on either, and neither tells the other anything new.
    alice2.wait(60_000);
    alice2.mark_read(&conv);
    net.run();
    assert_eq!(
        (seen_at(&alice, &conv, &id), seen_at(&alice2, &conv, &id)),
        (early, early)
    );
    // And over a restart of the device: it is kept.
    net.close(second);
    let alice2 = world.restart(alice2);
    assert_eq!(seen_at(&alice2, &conv, &id), early);
}

// ------------------------------------------------ what the fixes of stage C are

/// Everything a thread shows, line by line: who, what, its ticks, its reactions.
fn shown(peer: &Peer, conv: &str) -> Vec<(String, String, String, Vec<(String, Vec<String>)>)> {
    peer.lines(conv)
        .into_iter()
        .map(|line| {
            (
                line.from,
                line.text,
                line.state,
                line.reactions
                    .into_iter()
                    .map(|r| (r.emoji, r.by))
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn ticks_and_reactions_are_the_same_on_every_device_of_an_account_whichever_learned_them() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let mut net = Net::default();
    let conv = connected(&world, &mut net, &alice, &bob);

    // ---- ON THE FIRST DEVICE ONLY. A message over the channel: its "delivered" is the channel's ack, which is
    // no envelope; bob reads it (a receipt), and reacts; she reacts to one of his.
    let direct = alice.send(&conv, "over the channel");
    net.run();
    assert_eq!(alice.line(&conv, &direct).state, "delivered");
    let his = bob.send(&conv, "from bob");
    net.run();
    alice.mark_read(&conv);
    alice.react(&conv, &his, "heart", true);
    bob.mark_read(&conv);
    bob.react(&conv, &direct, "+1", true);
    net.run();
    assert_eq!(alice.line(&conv, &direct).state, "read");
    // (One he has and has not read.)
    let unread_one = alice.send(&conv, "delivered, not read");
    net.run();
    let first = shown(&alice, &conv);
    println!("{first:?}");
    assert_eq!(alice.line(&conv, &unread_one).state, "delivered");

    // ---- A SECOND DEVICE, with nothing, meets the first: it shows the same thread, ticks and reactions too.
    let alice2 = second_device(&world, "alice");
    let before = transactions(&world);
    let b = net
        .nodes
        .iter()
        .position(|node| node.peer.user == "bob")
        .unwrap();
    net.close(b);
    // (Bob goes on without a dock from here: what he sends and what is sent to him goes by the mailbox.)
    bob.done("intro_state", (false,));
    let one = 0;
    let two = net.open(&alice2);
    net.run();
    assert_eq!(
        (verified(&alice, "alice"), verified(&alice2, "alice")),
        (1, 1)
    );
    assert_eq!(shown(&alice2, &conv), first);
    assert_eq!(
        alice2
            .line(&conv, &direct)
            .reactions
            .iter()
            .map(|r| (r.emoji.as_str(), r.by.clone()))
            .collect::<Vec<_>>(),
        [("+1", vec!["bob".to_string()])]
    );
    assert_eq!(alice2.line(&conv, &his).reactions[0].by, ["alice"]);

    // ---- THE OTHER WAY: the first device's page is closed; things happen that only the SECOND learns.
    net.close(one);
    let later = alice2.send(&conv, "sent from the second device");
    // She takes her reaction back there, and puts another.
    alice2.react(&conv, &his, "heart", false);
    alice2.react(&conv, &his, "laugh", true);
    world.settle(&[&alice2, &bob]);
    // Bob reads everything and reacts; his receipts and his reaction reach the second device from the mailbox.
    bob.mark_read(&conv);
    bob.react(&conv, &later, "+1", true);
    bob.react(&conv, &direct, "+1", false);
    world.settle(&[&bob, &alice2]);
    assert_eq!(
        (
            alice2.line(&conv, &later).state.as_str(),
            alice2.line(&conv, &unread_one).state.as_str()
        ),
        ("read", "read")
    );
    let second = shown(&alice2, &conv);
    assert_ne!(second, first);
    // The first device knows none of it ...
    assert_eq!(shown(&alice, &conv), first);
    // ... until they meet: the same thread again. What was taken back is gone on both, what was put is on both.
    net.reopen(one);
    net.run();
    assert_eq!(shown(&alice, &conv), second);
    assert_eq!(shown(&alice2, &conv), second);
    assert_eq!(alice.line(&conv, &unread_one).state, "read");
    assert!(alice.line(&conv, &direct).reactions.is_empty());
    assert_eq!(
        alice
            .line(&conv, &his)
            .reactions
            .iter()
            .map(|r| r.emoji.as_str())
            .collect::<Vec<_>>(),
        ["laugh"]
    );

    // ---- ONCE. Meeting again changes nothing and moves no message; a receipt that comes a second time (the
    // other device got it from the mailbox as well) is the earlier time, kept.
    let (mails, parts) = (net.sent("mail"), net.sent("part"));
    net.close(two);
    net.reopen(two);
    net.run();
    net.close(one);
    net.reopen(one);
    net.run();
    assert_eq!((net.sent("mail"), net.sent("part")), (mails, parts));
    assert_eq!(
        (shown(&alice, &conv), shown(&alice2, &conv)),
        (second.clone(), second)
    );
    // And between her two devices: not one transaction (the ones made were alice2's and bob's mail to each other).
    assert_eq!(
        world.chain(|chain| chain.applied_by("alice").len() + chain.applied_by("bob").len()),
        transactions(&world)
    );
    assert!(transactions(&world) > before);
    assert_eq!(alice.status().pending + alice2.status().pending, 0);
}

#[test]
fn a_reaction_put_on_one_device_and_taken_back_on_another_while_apart_ends_as_it_was_last_said() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    let his = bob.send(&conv, "react to me");
    world.settle(&[&bob, &alice]);
    let alice2 = second_device(&world, "alice");
    let mut net = Net::default();
    let one = net.open(&alice);
    let two = net.open(&alice2);
    net.run();
    assert_eq!(alice2.texts(&conv), ["react to me"]);
    // Apart. The first puts a heart; a minute later (by its own clock) the second, which never saw it, puts
    // one and takes it back.
    net.close(one);
    net.close(two);
    alice.react(&conv, &his, "heart", true);
    alice2.wait(60_000);
    alice2.react(&conv, &his, "heart", true);
    alice2.react(&conv, &his, "heart", false);
    assert_eq!(
        (
            alice.line(&conv, &his).reactions.len(),
            alice2.line(&conv, &his).reactions.len()
        ),
        (1, 0)
    );
    // Together again, in either order of opening: taken back, because that was said last.
    net.reopen(two);
    net.reopen(one);
    net.run();
    assert_eq!(
        (
            alice.line(&conv, &his).reactions.len(),
            alice2.line(&conv, &his).reactions.len()
        ),
        (0, 0)
    );
    // And put again on the first, later still: on both.
    alice.wait(120_000);
    alice.react(&conv, &his, "heart", true);
    net.run();
    assert_eq!(
        (
            alice.line(&conv, &his).reactions.len(),
            alice2.line(&conv, &his).reactions.len()
        ),
        (1, 1)
    );
}

#[test]
fn a_message_that_arrives_late_stands_where_it_was_sent_and_a_clock_in_the_future_does_not_pin_it_last(
) {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let mut net = Net::default();
    let conv = connected(&world, &mut net, &alice, &bob);
    let cid = channels(&alice)[0].cid.clone();
    alice.wait(100_000);

    // Three of bob's, sent a second apart, arrive LAST FIRST (the third direct, the others late from elsewhere).
    alice.done(
        "rtc_frame",
        (cid.clone(), mail_at("bob", "alice", "third", 3, T0 + 3_000)),
    );
    assert_eq!(alice.texts(&conv), ["third"]);
    alice.done(
        "rtc_frame",
        (cid.clone(), mail_at("bob", "alice", "first", 1, T0 + 1_000)),
    );
    alice.done(
        "rtc_frame",
        (
            cid.clone(),
            mail_at("bob", "alice", "second", 2, T0 + 2_000),
        ),
    );
    assert_eq!(alice.texts(&conv), ["first", "second", "third"]);
    // What the list shows as the conversation's last line is still the last line.
    assert_eq!(alice.conv(&conv).unwrap().last_text, "third");
    // Two said at the same millisecond: the lower id first, whichever came first.
    alice.done(
        "rtc_frame",
        (
            cid.clone(),
            mail_at("bob", "alice", "same time, id 9", 9, T0 + 2_500),
        ),
    );
    alice.done(
        "rtc_frame",
        (
            cid.clone(),
            mail_at("bob", "alice", "same time, id 8", 8, T0 + 2_500),
        ),
    );
    assert_eq!(
        alice.texts(&conv),
        [
            "first",
            "second",
            "same time, id 8",
            "same time, id 9",
            "third"
        ]
    );
    // The same message a second time is no second line and moves nothing.
    alice.done(
        "rtc_frame",
        (cid.clone(), mail_at("bob", "alice", "first", 1, T0 + 1_000)),
    );
    assert_eq!(alice.texts(&conv).len(), 5);

    // A CLOCK A YEAR AHEAD. Its message is placed at the moment it arrived, so what is said afterwards comes
    // after it: two from that clock in the order they arrived (each its own moment), then one of hers, then
    // one of an honest clock.
    let year = 365 * 86_400_000u64;
    alice.done(
        "rtc_frame",
        (
            cid.clone(),
            mail_at(
                "bob",
                "alice",
                "from next year, came first",
                20,
                T0 + year + 1,
            ),
        ),
    );
    alice.done(
        "rtc_frame",
        (
            cid.clone(),
            mail_at("bob", "alice", "from next year, came second", 21, T0 + year),
        ),
    );
    alice.wait(50_000);
    alice.send(&conv, "hers, afterwards");
    alice.done(
        "rtc_frame",
        (
            cid.clone(),
            mail_at("bob", "alice", "bob, a little later", 22, T0 + 190_000),
        ),
    );
    alice.wait(50_000);
    let thread = [
        "first",
        "second",
        "same time, id 8",
        "same time, id 9",
        "third",
        "from next year, came first",
        "from next year, came second",
        "hers, afterwards",
        "bob, a little later",
    ];
    assert_eq!(alice.texts(&conv), thread);
    assert_eq!(alice.conv(&conv).unwrap().last_text, "bob, a little later");
    // The time shown beside it is the time it stands at: when it came, not next year.
    let shown_at = alice
        .lines(&conv)
        .iter()
        .find(|line| line.text == "from next year, came second")
        .unwrap()
        .sent_ms;
    assert!(
        shown_at < T0 + 1_000_000 && shown_at > T0 + 100_000,
        "{shown_at}"
    );
    // What she answers says a later time than the newest line here says, so that it stands after it on bob's
    // device, whose clock is a year ahead; on hers it stands at now.
    let hers = alice
        .lines(&conv)
        .into_iter()
        .find(|line| line.text == "hers, afterwards")
        .unwrap();
    assert!(hers.sent_ms < T0 + 1_000_000, "{}", hers.sent_ms);

    // THE SAME ON ANOTHER DEVICE OF HERS, which gets the lines in the order the first keeps them, with the
    // moments of arrival the first wrote down ...
    let alice2 = second_device(&world, "alice");
    net.open(&alice2);
    net.run();
    assert_eq!(alice2.texts(&conv), thread);
    // ... and on one that had some of them ALREADY, in another order, by its own clock: a third device that
    // was given the message from next year later than the first was, and the honest one before it.
    let alice3 = second_device(&world, "alice");
    alice3.open_dm("bob");
    // (Its clock is later than the first device's was when the message from next year came; bob's goes along.)
    alice3.wait(250_000);
    bob.wait(200_000);
    // (Its sisters' pages are closed meanwhile: it meets bob only.)
    net.close(0);
    net.close(2);
    net.open(&alice3);
    alice3.info(&conv);
    net.run();
    let theirs = channels(&alice3)
        .into_iter()
        .find(|channel| channel.account == "bob" && channel.verified)
        .expect("a channel of the third device and bob")
        .cid;
    alice3.done(
        "rtc_frame",
        (
            theirs.clone(),
            mail_at("bob", "alice", "bob, a little later", 22, T0 + 190_000),
        ),
    );
    alice3.done(
        "rtc_frame",
        (
            theirs.clone(),
            mail_at(
                "bob",
                "alice",
                "from next year, came first",
                20,
                T0 + year + 1,
            ),
        ),
    );
    assert_eq!(
        alice3.texts(&conv),
        ["bob, a little later", "from next year, came first"]
    );
    net.reopen(0);
    net.reopen(2);
    net.run();
    assert_eq!(
        alice3.texts(&conv),
        thread,
        "the earliest arrival holds: the line moved to where the first device has it"
    );
    assert_eq!(alice.texts(&conv), thread);
    assert_eq!(alice2.texts(&conv), thread);
}

#[test]
fn an_introduction_larger_than_the_introducer_passes_goes_in_parts_and_the_channel_is_made() {
    // (An offer with many candidates: 9 KB here, where the introducer passes 4096 bytes a blob.)
    for pad in [3_000, 9_000, wire::MAX_SDP] {
        let world = World::new();
        let (alice, bob) = (world.member("alice"), world.member("bob"));
        let conv = alice.open_dm("bob");
        bob.open_dm("alice");
        world.settle(&[&alice, &bob]);
        let mut net = Net {
            pad,
            ..Net::default()
        };
        net.open(&alice);
        net.open(&bob);
        let before = transactions(&world);
        alice.info(&conv);
        net.run();
        // The channel is there and verified, each side applied the WHOLE description (the played pages compare
        // it), and nothing went by the chain.
        assert_eq!(
            (verified(&alice, "bob"), verified(&bob, "alice")),
            (1, 1),
            "descriptions of {pad} bytes"
        );
        assert_eq!(transactions(&world), before);
        assert_eq!(channels(&alice)[0].via, "provider");
        // Small enough: one blob each, as before. Larger: parts, each within what the introducer passes (the
        // played introducer refuses a larger one), an offer's and an answer's.
        let least = if pad <= 3_000 {
            0
        } else {
            2 * pad.div_ceil(wire::PEER_PART_BYTES)
        };
        println!("descriptions of {pad} bytes: {} blobs through the introducer, {} of them parts, {} bytes", net.intro_blobs.iter().sum::<usize>(), net.intro_parts, net.intro_bytes.iter().sum::<usize>());
        assert!(
            (least..=least + 2).contains(&net.intro_parts),
            "descriptions of {pad} bytes: {} parts",
            net.intro_parts
        );
        // And a message goes over it.
        let id = alice.send(&conv, "over a channel introduced in parts");
        net.run();
        assert_eq!(
            (alice.line(&conv, &id).state.as_str(), transactions(&world)),
            ("delivered", before)
        );
    }
}

#[test]
fn parts_through_the_introducer_make_nothing_but_an_introduction_and_only_from_somebody_known() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let _mallory = world.member("mallory");
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    world.settle(&[&alice, &bob]);
    let mut net = Net::default();
    net.open(&alice);
    let part = |bytes: &[u8]| -> Vec<Vec<u8>> {
        chat_core::parts::split(bytes, wire::PEER_PART_BYTES)
            .unwrap()
            .into_iter()
            .map(|part| schema::pack(&ChatWire::Part(part)).unwrap())
            .collect()
    };
    // MAIL in parts through the introducer (bob's own, sealed for her): parts there carry introductions only.
    let mail = mail_of("bob", "alice", "not by this door", 7);
    for blob in part(&mail) {
        alice.done(
            "peer_in",
            ("bob".to_string(), "00000000000000b0".to_string(), blob),
        );
    }
    assert_eq!(alice.texts(&conv), Vec::<String>::new());
    // Parts from an account she does not know: not even kept.
    for blob in part(&vec![7u8; 9_000]) {
        alice.done(
            "peer_in",
            ("mallory".to_string(), "00000000000000c0".to_string(), blob),
        );
    }
    net.run();
    assert_eq!(channels(&alice), vec![]);
    assert!(net.links.is_empty());
}

// ---------------------------------------------- "Hide message length": device to device, and the fallback

/// The length of what a `mail` envelope sealed (the frame: its ciphertext less the AEAD's tag).
fn inside(envelope: &[u8]) -> usize {
    wire::unpack::<wire::Sealed>(&open_envelope(envelope).unwrap().body)
        .unwrap()
        .text
        .len()
        - 16
}
fn hide_length(peer: &Peer, on: bool) {
    peer.done(
        "set_settings",
        (chat_client_plugin::api::Settings { hide_length: on },),
    );
}
const SIXTY: &str = "The ferry leaves the north quay at seven; bring the blue one";

/// WHAT GOES DEVICE TO DEVICE IS ALWAYS FILLED UP, whatever the person set
/// for the chain: it costs nothing.
#[test]
fn over_a_channel_every_message_is_filled_up_also_with_the_setting_off() {
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let mut net = Net::default();
    let conv = connected(&world, &mut net, &alice, &bob);
    hide_length(&alice, false);
    hide_length(&bob, false);
    let before = transactions(&world);
    let one = alice.send(&conv, "k");
    alice.send(&conv, SIXTY);
    net.run();
    assert_eq!(bob.texts(&conv), ["k", SIXTY]);
    // His receipt and a reaction go over the channel too.
    bob.mark_read(&conv);
    bob.react(&conv, &one, "+", true);
    net.run();
    assert_eq!(alice.line(&conv, &one).state, "read");
    assert!(net.mails.len() >= 4, "{}", net.mails.len());
    assert!(
        net.mails.iter().all(|mail| inside(mail) == 256),
        "{:?}",
        net.mails
            .iter()
            .map(|mail| inside(mail))
            .collect::<Vec<_>>()
    );
    assert!(
        net.mails
            .iter()
            .all(|mail| mail.len() == net.mails[0].len()),
        "a text of 1, of 60, a receipt and a reaction are one length on the wire"
    );
    world.settle(&[&alice, &bob]);
    net.settle(&world);
    assert_eq!(
        transactions(&world),
        before,
        "and none of it was a transaction"
    );
}

/// A MESSAGE FIRST SEALED FOR A CHANNEL THAT FALLS BACK TO THE MAILBOX:
/// with the setting off, what the chain keeps is the same message SEALED
/// AGAIN with no zeros (the receiver drops a second copy by its id); with
/// it on, the same envelope goes as it is.
#[test]
fn a_message_that_falls_back_to_the_mailbox_is_sealed_again_with_no_zeros_where_the_setting_is_off()
{
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let mut net = Net::default();
    let conv = connected(&world, &mut net, &alice, &bob);
    let on_chain = |world: &World| {
        world.chain(|chain| {
            chain
                .inbox("bob")
                .iter()
                .map(|id| chain.mails[id].body.clone())
                .collect::<Vec<_>>()
        })
    };
    // His page is gone without a word: the frames go nowhere.
    let b = net
        .nodes
        .iter()
        .position(|node| node.peer.user == "bob")
        .unwrap();
    net.nodes[b].open = false;

    // ON (the default): what went over the channel, filled up, is what the chain keeps.
    let first = alice.send(&conv, "k");
    net.run();
    assert_eq!((net.mails.len(), inside(&net.mails[0])), (1, 256));
    alice.wait(ACK_MS + 1);
    net.settle(&world);
    assert_eq!(alice.line(&conv, &first).state, "sent");
    assert_eq!(
        on_chain(&world),
        [net.mails[0].clone()],
        "the same envelope"
    );

    // OFF: over the channel it is filled up all the same ...
    hide_length(&alice, false);
    let (decaps, signs) = (alice.decaps(), alice.signs());
    let second = alice.send(&conv, SIXTY);
    net.run();
    assert_eq!((net.mails.len(), inside(&net.mails[1])), (2, 256));
    assert_eq!(
        (alice.decaps(), alice.signs().0 - signs.0),
        (decaps, 1),
        "sealed once, for the channel"
    );
    // ... and ten seconds later the chain keeps it with nothing added: her device opened its own slot and sealed it again.
    alice.wait(ACK_MS + 1);
    net.settle(&world);
    assert_eq!(alice.line(&conv, &second).state, "sent");
    let kept = on_chain(&world);
    assert_eq!(kept.len(), 2);
    assert_ne!(kept[1], net.mails[1]);
    assert!(
        inside(&kept[1]) < 256 && inside(&kept[1]) > 60,
        "the count, the packed message, no zeros: {}",
        inside(&kept[1])
    );
    assert_eq!(net.mails[1].len() - kept[1].len(), 256 - inside(&kept[1]));
    assert_eq!(
        (alice.decaps().0 - decaps.0, alice.signs().0 - signs.0),
        (1, 2),
        "one slot opened, one more signature"
    );

    // He comes back: each message once, whichever copy he has.
    net.nodes[b].open = true;
    world.settle(&[&bob]);
    assert_eq!(bob.texts(&conv), ["k", SIXTY]);
    // And had the channel taken it after all, the copy from the chain is dropped by its id: (the same rule as ever.)
    world.settle(&[&alice, &bob]);
    assert!(world.chain(|chain| chain.mails.is_empty()));
}

/// With the setting off and no channel to the reader, the CHAIN keeps the
/// message as it is, and the account's OTHER DEVICE is sent it filled up
/// (device to device): the same message, sealed twice.
#[test]
fn with_the_setting_off_the_chain_has_no_zeros_and_the_accounts_other_device_is_sent_it_filled_up()
{
    let world = World::new();
    let (alice, bob) = (world.member("alice"), world.member("bob"));
    let conv = alice.open_dm("bob");
    bob.open_dm("alice");
    world.settle(&[&alice, &bob]);
    let second = second_device(&world, "alice");
    let mut net = Net::default();
    net.open(&alice);
    net.open(&second);
    net.run();
    net.settle(&world);
    assert_eq!(
        (verified(&alice, "alice"), verified(&second, "alice")),
        (1, 1)
    );
    hide_length(&alice, false);
    let already = net.mails.len();
    let id = alice.send(&conv, SIXTY);
    net.run();
    let kept = world.chain(|chain| {
        chain
            .inbox("bob")
            .iter()
            .map(|id| chain.mails[id].body.clone())
            .collect::<Vec<_>>()
    });
    assert_eq!(kept.len(), 1);
    assert!(inside(&kept[0]) < 256, "{}", inside(&kept[0]));
    let own: Vec<&Vec<u8>> = net.mails[already..].iter().collect();
    assert_eq!(own.len(), 1, "one frame to her other device");
    assert_eq!(inside(own[0]), 256);
    // Both are the message: bob reads the chain's, her other device the channel's (and drops the chain's copy by its id).
    world.settle(&[&alice, &second, &bob]);
    net.settle(&world);
    assert_eq!(bob.texts(&conv), [SIXTY]);
    assert_eq!(second.texts(&conv), [SIXTY]);
    assert_eq!(second.line(&conv, &id).id, id);
}

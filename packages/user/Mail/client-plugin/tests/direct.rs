//! The direct carrier: mail between two devices that are both here, with
//! no transaction, and the devices of one account kept alike. The page
//! (the dock's introducer, the RTCPeerConnection) is played by [`Net`].

mod common;
use common::*;
use mail_client_plugin::api::{folder, mark, state, Channel};
use std::collections::BTreeMap;

/// What the pages and the introducer between them do: every event a
/// plugin says to its page is carried out, until nobody says anything.
struct Net<'a> {
    devices: Vec<&'a Peer>,
    /// A connection's two ends: who offered, who answered.
    links: BTreeMap<String, (usize, Option<usize>, bool)>,
    /// Somebody in the middle: each end has a session with them, not with each other.
    middle: bool,
    /// Frames from this device are lost.
    mute: Option<usize>,
    /// What was said, by name.
    said: BTreeMap<String, usize>,
}

fn fingerprint(n: usize) -> Vec<u8> {
    vec![n as u8 + 1; 32]
}

impl<'a> Net<'a> {
    fn new(devices: &[&'a Peer]) -> Net<'a> {
        Net { devices: devices.to_vec(), links: BTreeMap::new(), middle: false, mute: None, said: BTreeMap::new() }
    }

    fn tell(&self, n: usize, method: &str, body: Vec<u8>) {
        let method = method.to_string();
        self.devices[n].on(move |host| host.raw(&method, body).map(drop)).unwrap();
    }

    fn up(&self) {
        for n in 0..self.devices.len() {
            self.tell(n, "intro_state", psio::to_pssz(&(true,)));
        }
    }

    fn count(&self, event: &str) -> usize {
        self.said.get(event).copied().unwrap_or(0)
    }

    fn pump(&mut self) {
        for _ in 0..400 {
            let mut any = false;
            for n in 0..self.devices.len() {
                let events = self.devices[n].on(|host| std::mem::take(&mut host.events));
                for (name, body) in events {
                    *self.said.entry(name.clone()).or_default() += 1;
                    match name.as_str() {
                        "peer_send" => {
                            any = true;
                            let (to, instance, bytes): (String, String, Vec<u8>) = psio::from_pssz(&body).unwrap();
                            for m in 0..self.devices.len() {
                                if m != n && self.devices[m].user == to && (instance.is_empty() || instance == format!("i{m}")) {
                                    self.tell(m, "peer_in", psio::to_pssz(&(self.devices[n].user.clone(), format!("i{n}"), bytes.clone())));
                                }
                            }
                        }
                        "rtc_offer" => {
                            any = true;
                            let (conn, _, _): (String, String, String) = psio::from_pssz(&body).unwrap();
                            self.links.insert(conn.clone(), (n, None, false));
                            self.tell(n, "rtc_local", psio::to_pssz(&(conn, format!("offer of {n}"))));
                        }
                        "rtc_answer" => {
                            any = true;
                            let (conn, _, _, sdp): (String, String, String, String) = psio::from_pssz(&body).unwrap();
                            let link = self.links.get_mut(&conn).expect("an answer to no offer");
                            assert_eq!(sdp, format!("offer of {}", link.0));
                            link.1 = Some(n);
                            self.tell(n, "rtc_local", psio::to_pssz(&(conn, format!("answer of {n}"))));
                        }
                        "rtc_accept" => {
                            any = true;
                            let (conn, _): (String, String) = psio::from_pssz(&body).unwrap();
                            let link = self.links.get_mut(&conn).unwrap();
                            link.2 = true;
                            let (a, b) = (link.0, link.1.unwrap());
                            // (With somebody in the middle each end sees THEIR certificate as the far one.)
                            let (far_a, far_b) = if self.middle { (fingerprint(98), fingerprint(99)) } else { (fingerprint(b), fingerprint(a)) };
                            self.tell(a, "rtc_open", psio::to_pssz(&(conn.clone(), fingerprint(a), far_a)));
                            self.tell(b, "rtc_open", psio::to_pssz(&(conn, fingerprint(b), far_b)));
                        }
                        "rtc_send" => {
                            any = true;
                            let (conn, bytes): (String, Vec<u8>) = psio::from_pssz(&body).unwrap();
                            let Some((a, Some(b), true)) = self.links.get(&conn).copied() else { continue };
                            if self.mute != Some(n) {
                                self.tell(if n == a { b } else { a }, "rtc_frame", psio::to_pssz(&(conn, bytes)));
                            }
                        }
                        "rtc_close" => {
                            any = true;
                            let (conn,): (String,) = psio::from_pssz(&body).unwrap();
                            if let Some((a, b, _)) = self.links.remove(&conn) {
                                let other = if n == a { b } else { Some(a) };
                                if let Some(other) = other {
                                    self.tell(other, "rtc_closed", psio::to_pssz(&(conn,)));
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            if !any {
                return;
            }
        }
        panic!("the devices never stopped talking");
    }
}

fn channels(peer: &Peer) -> Vec<Channel> {
    peer.call("channels", ()).unwrap()
}

fn expect(peer: &Peer, accounts: &[&str]) {
    peer.call::<_, ()>("expect", (accounts.iter().map(|s| s.to_string()).collect::<Vec<_>>(),)).unwrap()
}

fn transactions(chain: &Shared) -> usize {
    chain.lock().unwrap().applied.len()
}

fn wait(peers: &[&Peer], ms: u64) {
    for peer in peers {
        peer.on(move |host| host.wait(ms));
    }
}

/// Alice and Bob have mail with each other (one message by the mailbox), and their pages are in the dock.
fn acquainted<'a>(chain: &Shared, alice: &'a Peer, bob: &'a Peer) -> Net<'a> {
    open(alice);
    open(bob);
    assert!(send(alice, mail(&["bob"], "First", "By the mailbox, as strangers.")).refused.is_empty());
    assert_eq!(sync(bob), 1);
    assert_eq!(transactions(chain), 1);
    let mut net = Net::new(&[alice, bob]);
    net.up();
    net.pump();
    net
}

#[test]
fn two_people_who_are_both_here_write_to_each_other_with_no_transaction() {
    let chain = chain(&["alice", "bob"], &[]);
    let (alice, bob) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"));
    let mut net = acquainted(&chain, &alice, &bob);
    assert!(channels(&alice).is_empty(), "nothing is connected before somebody writes");
    // She starts writing to him: the two devices are introduced and verify each other meanwhile.
    expect(&alice, &["bob"]);
    net.pump();
    let (hers, his) = (channels(&alice), channels(&bob));
    assert!(hers.len() == 1 && hers[0].verified && hers[0].account == "bob" && !hers[0].own, "{hers:?}");
    assert!(his.len() == 1 && his[0].verified && his[0].account == "alice", "{his:?}");
    assert_eq!(transactions(&chain), 1, "the introduction and the handshake made no transaction");
    // She sends: over the channel. He has it at once, and says so; hers is sent.
    let mails_before = chain.lock().unwrap().mails.len();
    let sent = send(&alice, mail(&["bob"], "Second", "Directly, **no block** touched."));
    assert_eq!((sent.transactions, sent.state.as_str()), (0, state::SENDING));
    net.pump();
    assert_eq!(transactions(&chain), 1, "ZERO transactions for a message between two people who are both here");
    assert_eq!(chain.lock().unwrap().mails.len(), mails_before, "and nothing of it is on the chain");
    let line = threads(&bob, folder::INBOX, "Second").remove(0);
    assert!(line.unread && line.snippet == "Directly, no block touched.");
    let got = thread(&bob, &line.thread).messages.remove(0);
    assert!(got.direct && got.body == "Directly, **no block** touched." && got.from == "alice");
    let hers = thread(&alice, &sent.thread).messages.remove(0);
    assert_eq!((hers.state.as_str(), hers.direct), (state::SENT, true));
    // He answers the same way; a mailbox read later finds nothing more and sends nothing.
    let answer: Compose = bob.call("answer", (got.id.clone(), "reply".to_string())).unwrap();
    assert_eq!(send(&bob, Compose { body: format!("Yes.{}", answer.body), ..answer }).transactions, 0);
    net.pump();
    assert_eq!(thread(&alice, &sent.thread).messages.len(), 2);
    wait(&[&alice, &bob], 20_000);
    assert_eq!((sync(&alice), sync(&bob)), (0, 0));
    net.pump();
    assert_eq!(transactions(&chain), 1);
    assert_eq!(thread(&bob, &line.thread).messages.len(), 2, "each message once");
}

#[test]
fn a_message_nobody_acknowledges_goes_by_the_mailbox_once() {
    let chain = chain(&["alice", "bob"], &[]);
    let (alice, bob) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"));
    let mut net = acquainted(&chain, &alice, &bob);
    expect(&alice, &["bob"]);
    net.pump();
    assert!(channels(&alice)[0].verified);
    // His acknowledgement is lost (his frames do not arrive): hers stays "sending", and nothing is on the chain yet.
    net.mute = Some(1);
    let sent = send(&alice, mail(&["bob"], "Lost ack", "Did you get this?"));
    net.pump();
    assert_eq!(thread(&alice, &sent.thread).messages[0].state, state::SENDING);
    assert_eq!(transactions(&chain), 1);
    // Before the time is up a mailbox read changes nothing; after it, the same envelope goes by the mailbox.
    wait(&[&alice], 5_000);
    sync(&alice);
    assert_eq!(transactions(&chain), 1);
    wait(&[&alice], 6_000);
    sync(&alice);
    assert_eq!(transactions(&chain), 2, "one transaction, after ten seconds with no acknowledgement");
    let hers = thread(&alice, &sent.thread).messages.remove(0);
    assert_eq!((hers.state.as_str(), hers.direct), (state::SENT, false));
    // He had it from the channel already: the mailbox's copy is the same message, kept once.
    assert_eq!(sync(&bob), 0);
    assert_eq!(threads(&bob, folder::INBOX, "Lost").len(), 1);
    assert_eq!(thread(&bob, &threads(&bob, folder::INBOX, "Lost")[0].thread).messages.len(), 1);
}

#[test]
fn what_falls_back_to_the_mailbox_is_sealed_again_without_padding_where_the_sender_set_so() {
    let chain = chain(&["alice", "bob"], &[]);
    let (alice, bob) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"));
    let mut net = acquainted(&chain, &alice, &bob);
    let mut settings: mail_client_plugin::api::Settings = alice.call("settings", ()).unwrap();
    settings.hide_length = false;
    alice.call::<_, ()>("set_settings", (settings,)).unwrap();
    expect(&alice, &["bob"]);
    net.pump();
    assert!(channels(&alice)[0].verified);
    let before = transactions(&chain);
    net.mute = Some(1);
    let sent = send(&alice, mail(&["bob"], "Lost ack", "Did you get this? It went over the channel padded, as everything there does."));
    net.pump();
    assert_eq!(transactions(&chain), before);
    wait(&[&alice], 11_000);
    sync(&alice);
    assert_eq!(transactions(&chain), before + 1);
    // What the chain keeps is NOT what went over the channel: exactly the count, the compressed bytes and the seal.
    let text = {
        let chain = chain.lock().unwrap();
        let kept = chain.mails.values().last().unwrap(); // (the first is how they met)
        sealed_text(&kept.body)
    };
    assert_ne!(mail_core::pack::bucket(text - 16), text - 16, "{text}: no padding");
    assert_eq!(thread(&alice, &sent.thread).messages[0].state, state::SENT);
    // He had it from the channel: the mailbox's (another envelope of the same mail) is the same message, kept once.
    sync(&bob);
    assert_eq!(threads(&bob, folder::INBOX, "Lost").len(), 1);
    assert_eq!(thread(&bob, &threads(&bob, folder::INBOX, "Lost")[0].thread).messages.len(), 1);
}

#[test]
fn somebody_in_the_middle_is_never_verified_and_a_stranger_is_not_answered() {
    let chain = chain(&["alice", "bob", "mallory"], &[]);
    let (alice, bob, mallory) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"), Peer::start(&chain, "mallory"));
    let mut net = acquainted(&chain, &alice, &bob);
    // Each end's session is with somebody in the middle (another certificate): the signed fingerprints differ.
    net.middle = true;
    expect(&alice, &["bob"]);
    net.pump();
    assert!(channels(&alice).iter().all(|channel| !channel.verified) && channels(&bob).iter().all(|channel| !channel.verified));
    assert!(net.count("rtc_close") >= 1, "the channel is closed");
    // So what she writes goes by the mailbox: one transaction, and he reads it.
    let sent = send(&alice, mail(&["bob"], "Careful", "Not over that channel."));
    assert_eq!(sent.transactions, 1);
    assert_eq!(sync(&bob), 1);
    // A stranger (no mail with her, and she is not writing to them) learns nothing: no answer at all.
    open(&mallory);
    let mut strangers = Net::new(&[&mallory, &bob]);
    strangers.up();
    strangers.pump();
    let before = strangers.count("peer_send");
    expect(&mallory, &["bob"]);
    strangers.pump();
    assert_eq!(strangers.count("peer_send"), before + 1, "her hello goes out, and nothing comes back");
    assert!(channels(&bob).iter().all(|channel| channel.account != "mallory"));
}

#[test]
fn the_devices_of_one_account_are_kept_alike_stars_labels_drafts_and_what_was_sent() {
    let chain = chain(&["alice", "bob"], &[]);
    let (phone, bob) = (Peer::start(&chain, "alice"), Peer::start(&chain, "bob"));
    open(&phone);
    open(&bob);
    // On her phone: she sends one, gets one, stars it, labels it, and leaves a draft.
    let sent = send(&phone, mail(&["bob"], "From the phone", "Sent before the laptop was ever opened."));
    assert!(send(&bob, mail(&["alice"], "To her", "Read me on both.")).refused.is_empty());
    assert_eq!(sync(&phone), 1);
    let got = threads(&phone, folder::INBOX, "").remove(0);
    mark(&phone, &[&got.thread], mark::STAR, true);
    phone.call::<_, ()>("label", (vec![got.thread.clone()], "Work".to_string(), true, true)).unwrap();
    let draft: String = phone.call("save_draft", (mail(&["bob"], "Half a thought", "I was going to say"),)).unwrap();
    let before = transactions(&chain);
    // Her laptop: the same passkey, another device. It reads the mailbox (what was sent TO her), and nothing else yet.
    let laptop = Peer::start(&chain, "alice");
    open(&laptop);
    sync(&laptop);
    assert_eq!(threads(&laptop, folder::INBOX, "").len(), 1);
    assert!(threads(&laptop, folder::SENT, "").is_empty() && !threads(&laptop, folder::INBOX, "")[0].starred);
    // Both pages are in the dock: the two devices find each other, verify, and say what each holds.
    let mut net = Net::new(&[&phone, &laptop]);
    net.up();
    net.pump();
    let own = channels(&laptop);
    assert!(own.len() == 1 && own[0].verified && own[0].own, "{own:?}");
    let status: Status = laptop.call("status", ()).unwrap();
    assert_eq!(status.devices, 1);
    let line = threads(&laptop, folder::INBOX, "").remove(0);
    assert!(line.starred && line.labels == vec!["Work".to_string()], "the star and the label came: {line:?}");
    let there = threads(&laptop, folder::SENT, "");
    assert!(there.len() == 1 && there[0].subject == "From the phone", "what the phone sent is under Sent on the laptop");
    assert_eq!(thread(&laptop, &sent.thread).messages[0].body, "Sent before the laptop was ever opened.");
    let drafts = threads(&laptop, folder::DRAFTS, "");
    assert!(drafts.len() == 1 && drafts[0].subject == "Half a thought");
    // From then on, at once and both ways: a star taken off on the laptop, a draft discarded on the phone,
    // a message sent from the laptop, a message that arrives on the phone.
    mark(&laptop, &[&line.thread], mark::UNSTAR, true);
    phone.call::<_, ()>("discard_draft", (draft,)).unwrap();
    let second = send(&laptop, mail(&["bob"], "From the laptop", "Now from here."));
    assert!(send(&bob, mail(&["alice"], "Another", "For both again.")).refused.is_empty());
    assert_eq!(sync(&phone), 1);
    net.pump();
    assert!(!threads(&phone, folder::INBOX, "To her")[0].starred);
    assert!(threads(&laptop, folder::DRAFTS, "").is_empty());
    assert_eq!(thread(&phone, &second.thread).messages[0].state, state::SENT);
    assert_eq!(threads(&laptop, folder::INBOX, "Another").len(), 1, "the laptop has it before it reads the mailbox");
    assert_eq!(sync(&laptop), 0, "and the mailbox's copy is the same message");
    // None of it made a transaction but the sends themselves.
    assert_eq!(transactions(&chain), before + 2);
    // With "Sync between my devices" off nothing is said to the other device.
    let mut settings: Settings = laptop.call("settings", ()).unwrap();
    settings.sync_devices = false;
    laptop.call::<_, ()>("set_settings", (settings,)).unwrap();
    net.pump();
    let frames = net.count("rtc_send");
    mark(&laptop, &[&line.thread], mark::STAR, true);
    net.pump();
    assert_eq!(net.count("rtc_send"), frames);
    assert!(!threads(&phone, folder::INBOX, "To her")[0].starred);
}

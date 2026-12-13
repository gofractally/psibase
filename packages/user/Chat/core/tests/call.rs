//! A call's offer and answer (`chat_core::call`): signed and sealed with
//! the DTLS fingerprints of both ends, checked against the connection that
//! stands; a swapped fingerprint, a forged or replayed offer, the bounds,
//! glare, and what became of a call as two devices of one account say it.

mod common;
use chat_core::call::{self, CallError, FRESH_MS};
use chat_core::group::Group;
use chat_core::receive::{Received, Reject};
use chat_core::seal::{Kind, OpenError};
use chat_core::state::{self, StateMap};
use chat_core::wire::{
    self, call_outcome, Body, CallLog, CallSignal, CallWhat, Create, Message, What, MAX_SDP,
};
use chat_core::{conv, schema};
use common::*;

const CALL: [u8; 16] = [0xca; 16];
const DEV_A: [u8; 16] = [0xa1; 16];
const DEV_B: [u8; 16] = [0xb1; 16];

fn colons(fp: &[u8; 32]) -> String {
    fp.iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// A description as a browser makes one: a session, two media sections of one bundle, one certificate.
fn sdp(fp: &[u8; 32]) -> String {
    format!("v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\ns=-\r\nt=0 0\r\na=group:BUNDLE 0 1\r\nm=audio 9 UDP/TLS/RTP/SAVPF 111\r\na=fingerprint:sha-256 {0}\r\na=setup:actpass\r\nm=video 9 UDP/TLS/RTP/SAVPF 96\r\na=fingerprint:sha-256 {0}\r\n", colons(fp))
}

fn signal(from: &Who, to: &Who, at: u64, what: CallWhat) -> (wire::Sealed, Kind) {
    let kind = call::kind_of(&what);
    let message = Message {
        id: [at as u8; 16],
        conv: conv::dm(from.account, to.account),
        sent_ms: at,
        body: Body::Call(CallSignal {
            call: CALL,
            from_device: DEV_A,
            to_device: None,
            what,
        }),
    };
    (
        seal_as(from, &[to.pin()], &message, &rnd(at as u8), kind).unwrap(),
        kind,
    )
}

fn opened(
    me: &Who,
    sealed: &wire::Sealed,
    sender: &Who,
    kind: Kind,
) -> Result<CallSignal, OpenError> {
    open_as(me, sealed, &sender.pin(), kind).map(|message| match message.body {
        Body::Call(signal) => signal,
        other => panic!("{other:?}"),
    })
}

const FP_A: [u8; 32] = [0xaa; 32];
const FP_B: [u8; 32] = [0xbb; 32];
const FP_M: [u8; 32] = [0x66; 32];

#[test]
fn the_fingerprint_of_a_description_is_read_or_nothing_is() {
    assert_eq!(call::sdp_fingerprint(&sdp(&FP_A)), Some(FP_A));
    // Lower case, "\n" alone: the same.
    assert_eq!(
        call::sdp_fingerprint(
            &sdp(&FP_A)
                .to_lowercase()
                .replace("\r\n", "\n")
                .replace("a=fingerprint:sha-256", "a=fingerprint:SHA-256")
        ),
        Some(FP_A)
    );
    assert_eq!(
        call::sdp_fingerprint("v=0\r\nm=audio 9 RTP 0\r\n"),
        None,
        "none named"
    );
    // TWO DIFFERENT certificates: which the connection uses is not known.
    assert_eq!(
        call::sdp_fingerprint(&format!(
            "{}a=fingerprint:sha-256 {}\r\n",
            sdp(&FP_A),
            colons(&FP_M)
        )),
        None
    );
    // Another hash beside it: the connection could be bound to that one.
    assert_eq!(
        call::sdp_fingerprint(&format!("{}a=fingerprint:sha-1 AA:BB\r\n", sdp(&FP_A))),
        None
    );
    assert_eq!(
        call::sdp_fingerprint(&format!(
            "a=fingerprint:sha-256 {}\r\n",
            &colons(&FP_A)[..92]
        )),
        None,
        "31 bytes"
    );
    assert_eq!(
        call::sdp_fingerprint(&format!("a=fingerprint:sha-256 {}:00\r\n", colons(&FP_A))),
        None,
        "33 bytes"
    );
    assert_eq!(
        call::sdp_fingerprint(&format!(
            "a=fingerprint:sha-256 {}\r\n",
            colons(&FP_A).replace("AA:AA", "AAAA")
        )),
        None
    );
    assert_eq!(
        call::sdp_fingerprint(&format!("a=fingerprint:sha-256 {} more\r\n", colons(&FP_A))),
        None
    );
}

#[test]
fn an_offer_and_its_answer_bind_both_certificates_and_the_connection_is_checked_against_them() {
    let (alice, bob) = (who(1), who(2));
    // ALICE OFFERS: the fingerprint is read out of the description that is sent, and signed with it.
    let offer = call::make_offer(true, false, sdp(&FP_A)).unwrap();
    assert_eq!(offer.fp, FP_A);
    let (sealed, kind) = signal(&alice, &bob, 1000, CallWhat::Offer(offer.clone()));
    assert_eq!(kind, Kind::CallOffer);
    // It rides its own envelope, sealed; opened by bob only, verified under alice's pinned key.
    let packed = schema::pack(&schema::ChatWire::CallOffer(sealed.clone())).unwrap();
    assert!(matches!(
        schema::open(schema::Carrier::Peer, &packed),
        Ok((schema::ChatWire::CallOffer(_), None))
    ));
    let heard = opened(&bob, &sealed, &alice, kind).unwrap();
    let CallWhat::Offer(heard_offer) = heard.what else {
        panic!()
    };
    assert_eq!(call::check_offer(&heard_offer), Ok(()));
    // BOB ANSWERS: his certificate, and the one of the offer he answers.
    let answer = call::make_answer(true, heard_offer.fp, sdp(&FP_B)).unwrap();
    assert_eq!((answer.fp, answer.offer_fp), (FP_B, FP_A));
    let (sealed_answer, kind) = signal(&bob, &alice, 1001, CallWhat::Answer(answer));
    assert_eq!(kind, Kind::CallAnswer);
    let CallWhat::Answer(heard_answer) = opened(&alice, &sealed_answer, &bob, kind).unwrap().what
    else {
        panic!()
    };
    assert_eq!(call::check_answer(&heard_answer, &offer.fp), Ok(()));
    // THE CONNECTION THAT STANDS, at each end: its own certificate as it signed it, the other's as THE OTHER signed it.
    assert_eq!(
        call::check_connection(&offer.fp, &heard_answer.fp, &FP_A, &FP_B),
        Ok(())
    );
    assert_eq!(
        call::check_connection(&heard_answer.fp, &heard_offer.fp, &FP_B, &FP_A),
        Ok(())
    );
    // SOMEBODY IN THE MIDDLE has another certificate towards each side: refused at both.
    assert_eq!(
        call::check_connection(&offer.fp, &heard_answer.fp, &FP_A, &FP_M),
        Err(CallError::WrongFingerprint)
    );
    assert_eq!(
        call::check_connection(&heard_answer.fp, &heard_offer.fp, &FP_B, &FP_M),
        Err(CallError::WrongFingerprint)
    );
    assert_eq!(
        call::check_connection(&offer.fp, &heard_answer.fp, &FP_M, &FP_B),
        Err(CallError::WrongFingerprint)
    );
}

#[test]
fn a_swapped_fingerprint_is_refused_wherever_it_is_swapped() {
    let (alice, bob, mallory) = (who(1), who(2), who(66));
    // In the description, the field left: the two disagree.
    let mut offer = call::make_offer(false, false, sdp(&FP_A)).unwrap();
    offer.sdp = sdp(&FP_M);
    assert_eq!(
        call::check_offer(&offer),
        Err(CallError::FieldAndSdpDisagree)
    );
    // In the field, the description left.
    let mut offer = call::make_offer(false, false, sdp(&FP_A)).unwrap();
    offer.fp = FP_M;
    assert_eq!(
        call::check_offer(&offer),
        Err(CallError::FieldAndSdpDisagree)
    );
    // BOTH swapped (a whole offer of mallory's), signed by mallory in alice's name: the signature is not alice's.
    let forged = call::make_offer(false, false, sdp(&FP_M)).unwrap();
    let (sealed, kind) = signal(
        &mallory.claiming(alice.account, 1),
        &bob,
        1000,
        CallWhat::Offer(forged),
    );
    assert_eq!(
        opened(&bob, &sealed, &alice, kind),
        Err(OpenError::BadSignature)
    );
    // Alice's real envelope with one bit of its ciphertext turned (the description is in it): not hers any more.
    let (mut sealed, kind) = signal(
        &alice,
        &bob,
        1000,
        CallWhat::Offer(call::make_offer(false, false, sdp(&FP_A)).unwrap()),
    );
    let at = sealed.text.len() / 2;
    sealed.text[at] ^= 1;
    assert_eq!(
        opened(&bob, &sealed, &alice, kind),
        Err(OpenError::BadSignature)
    );
    // AN ANSWER to another offer than mine; one whose field and description disagree; my own description sent back.
    let answer = call::make_answer(false, FP_A, sdp(&FP_B)).unwrap();
    assert_eq!(
        call::check_answer(&answer, &FP_M),
        Err(CallError::NotMyOffer)
    );
    let mut swapped = answer.clone();
    swapped.sdp = sdp(&FP_M);
    assert_eq!(
        call::check_answer(&swapped, &FP_A),
        Err(CallError::FieldAndSdpDisagree)
    );
    let mut swapped = answer.clone();
    swapped.fp = FP_M;
    assert_eq!(
        call::check_answer(&swapped, &FP_A),
        Err(CallError::FieldAndSdpDisagree)
    );
    assert_eq!(
        call::make_answer(false, FP_A, sdp(&FP_A)),
        Err(CallError::Reflected)
    );
    let reflected = wire::CallAnswer {
        video: false,
        fp: FP_A,
        offer_fp: FP_A,
        sdp: sdp(&FP_A),
    };
    assert_eq!(
        call::check_answer(&reflected, &FP_A),
        Err(CallError::Reflected)
    );
}

#[test]
fn an_offer_never_opens_as_another_kind_and_only_its_reader_opens_it() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let (sealed, kind) = signal(
        &alice,
        &bob,
        1000,
        CallWhat::Offer(call::make_offer(true, false, sdp(&FP_A)).unwrap()),
    );
    for other in [Kind::Mail, Kind::Intro, Kind::CallAnswer, Kind::Call] {
        assert_eq!(
            opened(&bob, &sealed, &alice, other),
            Err(OpenError::BadSignature),
            "{other:?}"
        );
    }
    assert!(matches!(
        open_as(&carol, &sealed, &alice.pin(), kind),
        Err(OpenError::NotForMe)
    ));
    // A hang-up is not an answer either.
    let (sealed, kind) = signal(&bob, &alice, 1001, CallWhat::Decline);
    assert_eq!(kind, Kind::Call);
    assert_eq!(
        opened(&alice, &sealed, &bob, Kind::CallAnswer),
        Err(OpenError::BadSignature)
    );
    assert_eq!(
        opened(&alice, &sealed, &bob, kind).map(|signal| signal.what),
        Ok(CallWhat::Decline)
    );
}

#[test]
fn a_replayed_offer_is_refused_by_its_age_and_by_its_id() {
    let (alice, bob) = (who(1), who(2));
    let (sealed, kind) = signal(
        &alice,
        &bob,
        200,
        CallWhat::Offer(call::make_offer(true, false, sdp(&FP_A)).unwrap()),
    );
    // The time it says is inside what alice signed: nobody can make it younger.
    let message = open_as(&bob, &sealed, &alice.pin(), kind).unwrap();
    assert!(call::fresh(700, message.sent_ms) && call::fresh(200 + FRESH_MS, message.sent_ms));
    assert!(
        !call::fresh(200 + FRESH_MS + 1, message.sent_ms),
        "an old offer sent again"
    );
    assert!(
        !call::fresh(1, FRESH_MS + 2),
        "or one from a clock far ahead"
    );
    // Inside that time: the receive rules know its id (`Lookup::seen`), as for any message.
    let book = World::knowing(&[&alice, &bob]);
    assert!(matches!(
        receive_as(&bob, &sealed, &book, kind),
        Received::Accepted(_)
    ));
    book.seen.borrow_mut().insert((alice.account, message.id));
    assert_eq!(receive_as(&bob, &sealed, &book, kind), Received::Duplicate);
}

#[test]
fn a_signal_is_of_the_conversation_of_the_two_or_of_a_group_both_are_in() {
    let (alice, bob, carol) = (who(1), who(2), who(3));
    let mut book = World::knowing(&[&alice, &bob, &carol]);
    let make = |from: &Who, conv: [u8; 16], n: u8| {
        let message = Message {
            id: [n; 16],
            conv,
            sent_ms: 5,
            body: Body::Call(CallSignal {
                call: CALL,
                from_device: DEV_A,
                to_device: Some(DEV_B),
                what: CallWhat::Ringing,
            }),
        };
        seal_as(from, &[bob.pin()], &message, &rnd(n), Kind::Call).unwrap()
    };
    assert!(matches!(
        receive_as(
            &bob,
            &make(&alice, conv::dm(alice.account, bob.account), 1),
            &book,
            Kind::Call
        ),
        Received::Accepted(_)
    ));
    // Of another pair's conversation, or of a group nobody here knows.
    assert_eq!(
        receive_as(
            &bob,
            &make(&alice, conv::dm(alice.account, carol.account), 2),
            &book,
            Kind::Call
        ),
        Received::Rejected(Reject::UnknownConversation)
    );
    // A group both are members of; one the sender is not in.
    let group = conv::group(alice.account, &[9; 16]);
    let mut log = Group::new(group);
    let op = make_op(
        &log,
        &alice,
        1,
        What::Create(Create {
            name: "two".into(),
            members: vec![bob.account],
            salt: [9; 16],
        }),
    );
    log.apply(&op, book.key_of()).unwrap();
    book.groups.insert(group, log);
    assert!(matches!(
        receive_as(&bob, &make(&alice, group, 3), &book, Kind::Call),
        Received::Accepted(_)
    ));
    assert_eq!(
        receive_as(&bob, &make(&carol, group, 4), &book, Kind::Call),
        Received::Rejected(Reject::NotMember)
    );
    // FROM MY OWN OTHER DEVICE ("taken there"): of dm(me, me) and nothing else.
    assert!(matches!(
        receive_as(
            &bob,
            &make(&bob, conv::dm(bob.account, bob.account), 5),
            &book,
            Kind::Call
        ),
        Received::Accepted(_)
    ));
    assert_eq!(
        receive_as(
            &bob,
            &make(&bob, conv::dm(alice.account, bob.account), 6),
            &book,
            Kind::Call
        ),
        Received::Rejected(Reject::NotOwn)
    );
}

#[test]
fn the_bounds_of_a_call() {
    assert_eq!(
        call::make_offer(true, false, String::new()),
        Err(CallError::BadSdp)
    );
    let long = format!("{}{}", sdp(&FP_A), "a=x\r\n".repeat(MAX_SDP / 5));
    assert!(long.len() > MAX_SDP);
    assert_eq!(
        call::make_offer(true, false, long.clone()),
        Err(CallError::BadSdp)
    );
    assert_eq!(call::make_answer(true, FP_A, long), Err(CallError::BadSdp));
    assert_eq!(
        call::make_offer(true, false, "v=0\r\n".into()),
        Err(CallError::NoFingerprint)
    );
    // THE LARGEST OFFER (a description of MAX_SDP bytes) sealed to one account fits one frame of a channel, and
    // through the introducer it is a few parts.
    let (alice, bob) = (who(1), who(2));
    let mut most = sdp(&FP_A);
    while most.len() + 80 <= MAX_SDP {
        most.push_str(&format!(
            "a=candidate:{} 1 udp 2113937151 10.0.0.1 5000 typ host\r\n",
            most.len()
        ));
    }
    let (sealed, _) = signal(
        &alice,
        &bob,
        9,
        CallWhat::Offer(call::make_offer(true, true, most).unwrap()),
    );
    let packed = schema::pack(&schema::ChatWire::CallOffer(sealed)).unwrap();
    println!(
        "SIZE the largest call-offer envelope: {} bytes",
        packed.len()
    );
    assert!(packed.len() <= wire::MAX_CALL && wire::MAX_CALL + 64 <= wire::MAX_FRAME);
    assert!(
        chat_core::parts::split(&packed, wire::PEER_PART_BYTES)
            .unwrap()
            .len()
            <= 4
    );
    // A group call is at most four: three connections a device.
    assert_eq!(wire::MAX_CALL_PARTIES, 4);
}

#[test]
fn when_both_offer_at_once_the_lower_accounts_offer_stands() {
    let (alice, bob) = (who(1).account, who(2).account);
    assert!(alice < bob);
    assert!(call::my_offer_stands(alice, bob) && !call::my_offer_stands(bob, alice));
}

fn log(outcome: u8, secs: u32) -> Vec<u8> {
    wire::pack(&CallLog {
        from: 1001,
        video: true,
        outcome,
        at_ms: 77,
        secs,
        peer: 1002,
    })
    .unwrap()
}

#[test]
fn what_became_of_a_call_is_the_greater_word_on_every_device() {
    // One device of the account rang and saw the call missed; the other answered and talked 192 s; a third
    // says the same call lasted 190 s. In every order of meeting, all three say: answered, 192 s.
    let key = "call/00/01";
    let words = [
        (call_outcome::MISSED, 0u32),
        (call_outcome::ANSWERED, 192),
        (call_outcome::ANSWERED, 190),
        (call_outcome::DECLINED, 0),
    ];
    let entries: Vec<wire::Entry> = words
        .iter()
        .enumerate()
        .map(|(n, (outcome, secs))| {
            let mut map = StateMap::new([n as u8 + 1; 16]);
            // (The one that says the least says it LAST, with the highest stamp: the stamp does not decide.)
            for _ in 0..(8 - n) {
                map.set("pad", &[n as u8]);
            }
            map.set(key, &log(*outcome, *secs)).unwrap()
        })
        .collect();
    for order in [[0, 1, 2, 3], [3, 2, 1, 0], [1, 0, 3, 2], [2, 3, 0, 1]] {
        let mut map = StateMap::new([9; 16]);
        for at in order {
            map.merge(std::slice::from_ref(&entries[at]));
        }
        let held = state::call_log(map.entry_of(key).unwrap()).unwrap();
        assert_eq!(
            (held.outcome, held.secs),
            (call_outcome::ANSWERED, 192),
            "{order:?}"
        );
    }
    // What is no call log (an outcome there is none of, other bytes) loses to any that is.
    let mut map = StateMap::new([9; 16]);
    let junk = StateMap::new([8; 16]).set(key, &log(99, 5)).unwrap();
    map.merge(&[junk]);
    map.merge(std::slice::from_ref(&entries[0]));
    assert_eq!(
        state::call_log(map.entry_of(key).unwrap()).unwrap().outcome,
        call_outcome::MISSED
    );
}

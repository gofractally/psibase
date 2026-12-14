mod common;
use chat_core::conv;
use chat_core::hello::{
    make_call_bind, make_hello, make_proof, verify_call_bind, verify_hello, verify_proof,
    HelloError,
};
use chat_core::parts::{part_id, split, Assembler, PartError};
use chat_core::recon::{self, Collector, ReconError};
use chat_core::seal::seal;
use chat_core::wire::{
    self, Attachment, Body, Have, Part, Space, MAX_FRAME, MAX_IDS_PER_FRAME, MAX_PARTS,
    MAX_PART_BYTES, MAX_RECON_IDS, MAX_SEALED, MAX_SIGNAL, SIGNAL_PART_BYTES, SPACE_MESSAGES,
};
use common::*;

const FP_A: [u8; 32] = [0xA1; 32];
const FP_B: [u8; 32] = [0xB2; 32];
const FP_M1: [u8; 32] = [0xE1; 32];
const FP_M2: [u8; 32] = [0xE2; 32];

#[test]
fn hello_and_proof_verify_on_both_sides_of_one_session() {
    let (alice, bob) = (who(1), who(2));
    let ha = make_hello(&alice.id, alice.account, 1, [1; 16], [0x11; 32], FP_A, FP_B);
    let hb = make_hello(&bob.id, bob.account, 1, [2; 16], [0x22; 32], FP_B, FP_A);
    // Through the wire, as frames.
    let ha = match open_frame(&chat_core::schema::pack(&Frame::Hello(ha)).unwrap()).unwrap() {
        Frame::Hello(h) => h,
        _ => panic!(),
    };
    assert_eq!(verify_hello(&hb.hello, &ha, &alice.pin()), Ok(()));
    assert_eq!(verify_hello(&ha.hello, &hb, &bob.pin()), Ok(()));
    let pa = make_proof(&alice.id, &ha.hello, &hb.hello);
    let pb = make_proof(&bob.id, &hb.hello, &ha.hello);
    assert_eq!(
        verify_proof(&hb.hello, &ha.hello, &pa, &alice.pin()),
        Ok(())
    );
    assert_eq!(verify_proof(&ha.hello, &hb.hello, &pb, &bob.pin()), Ok(()));
    // A proof is one side's: bob's does not pass as alice's, nor alice's sent back to her.
    assert_eq!(
        verify_proof(&hb.hello, &ha.hello, &pb, &alice.pin()),
        Err(HelloError::BadSignature)
    );
    assert_eq!(
        verify_proof(&ha.hello, &hb.hello, &pa, &bob.pin()),
        Err(HelloError::BadSignature)
    );
}

#[test]
fn two_devices_of_one_account_verify_each_other() {
    let alice = who(1);
    let h1 = make_hello(&alice.id, alice.account, 1, [1; 16], [0x11; 32], FP_A, FP_B);
    let h2 = make_hello(&alice.id, alice.account, 1, [2; 16], [0x22; 32], FP_B, FP_A);
    assert_eq!(verify_hello(&h1.hello, &h2, &alice.pin()), Ok(()));
    assert_eq!(verify_hello(&h2.hello, &h1, &alice.pin()), Ok(()));
    let p1 = make_proof(&alice.id, &h1.hello, &h2.hello);
    assert_eq!(
        verify_proof(&h2.hello, &h1.hello, &p1, &alice.pin()),
        Ok(())
    );
    // Its own proof reflected is not the other device's.
    assert_eq!(
        verify_proof(&h1.hello, &h2.hello, &p1, &alice.pin()),
        Err(HelloError::BadSignature)
    );
    // Its own Hello reflected: the fingerprints are not mirrored; and were
    // they equal, the device and the nonce are its own.
    assert_eq!(
        verify_hello(&h1.hello, &h1, &alice.pin()),
        Err(HelloError::WrongFingerprint)
    );
    let same = make_hello(&alice.id, alice.account, 1, [1; 16], [0x11; 32], FP_A, FP_A);
    assert_eq!(
        verify_hello(&same.hello, &same, &alice.pin()),
        Err(HelloError::Reflected)
    );
}

#[test]
fn a_man_in_the_middle_who_swapped_the_sdp_is_refused_by_the_fingerprints() {
    let (alice, bob) = (who(1), who(2));
    // Mallory sits between: alice's session is A <-> M1, bob's is M2 <-> B.
    let ha = make_hello(
        &alice.id,
        alice.account,
        1,
        [1; 16],
        [0x11; 32],
        FP_A,
        FP_M1,
    );
    let hb = make_hello(&bob.id, bob.account, 1, [2; 16], [0x22; 32], FP_B, FP_M2);
    // She passes each side's genuine, signed Hello to the other.
    assert_eq!(
        verify_hello(&hb.hello, &ha, &alice.pin()),
        Err(HelloError::WrongFingerprint)
    );
    assert_eq!(
        verify_hello(&ha.hello, &hb, &bob.pin()),
        Err(HelloError::WrongFingerprint)
    );
    // She cannot rewrite the fingerprints: the Hello is signed.
    let mut rewritten = ha.clone();
    rewritten.hello.fp_local = FP_M2;
    rewritten.hello.fp_remote = FP_B;
    assert_eq!(
        verify_hello(&hb.hello, &rewritten, &alice.pin()),
        Err(HelloError::BadSignature)
    );
    // Only one of the two right is not enough.
    let half = make_hello(
        &alice.id,
        alice.account,
        1,
        [1; 16],
        [0x11; 32],
        FP_M2,
        FP_M1,
    );
    assert_eq!(
        verify_hello(&hb.hello, &half, &alice.pin()),
        Err(HelloError::WrongFingerprint)
    );
}

#[test]
fn a_hello_signed_by_another_key_or_for_another_account_or_version_is_refused() {
    let (alice, bob, mallory) = (who(1), who(2), who(66));
    let hb = make_hello(&bob.id, bob.account, 1, [2; 16], [0x22; 32], FP_B, FP_A);
    // Mallory, with the right fingerprints (her own session with bob), as alice.
    let forged = make_hello(
        &mallory.id,
        alice.account,
        1,
        [1; 16],
        [0x11; 32],
        FP_A,
        FP_B,
    );
    assert_eq!(
        verify_hello(&hb.hello, &forged, &alice.pin()),
        Err(HelloError::BadSignature)
    );
    // As herself, on a channel that was introduced as alice's.
    let hers = make_hello(
        &mallory.id,
        mallory.account,
        1,
        [1; 16],
        [0x11; 32],
        FP_A,
        FP_B,
    );
    assert_eq!(
        verify_hello(&hb.hello, &hers, &alice.pin()),
        Err(HelloError::WrongAccount)
    );
    // Alice at a key version bob has not pinned.
    let v2 = make_hello(&alice.id, alice.account, 2, [1; 16], [0x11; 32], FP_A, FP_B);
    assert_eq!(
        verify_hello(&hb.hello, &v2, &alice.pin()),
        Err(HelloError::WrongKeyVersion)
    );
    // A proof from mallory for alice's genuine Hello.
    let ha = make_hello(&alice.id, alice.account, 1, [1; 16], [0x11; 32], FP_A, FP_B);
    let forged = make_proof(&mallory.id, &ha.hello, &hb.hello);
    assert_eq!(
        verify_proof(&hb.hello, &ha.hello, &forged, &alice.pin()),
        Err(HelloError::BadSignature)
    );
}

#[test]
fn a_replayed_hello_with_its_old_proof_does_not_verify_against_a_fresh_nonce() {
    let (alice, bob) = (who(1), who(2));
    // An earlier session, recorded whole.
    let old_a = make_hello(&alice.id, alice.account, 1, [1; 16], [0x11; 32], FP_A, FP_B);
    let old_b = make_hello(&bob.id, bob.account, 1, [2; 16], [0x22; 32], FP_B, FP_A);
    let old_proof = make_proof(&alice.id, &old_a.hello, &old_b.hello);
    assert_eq!(
        verify_proof(&old_b.hello, &old_a.hello, &old_proof, &alice.pin()),
        Ok(())
    );
    // Now, at worst with the same certificates: bob's Hello has a fresh nonce.
    let new_b = make_hello(&bob.id, bob.account, 1, [2; 16], [0x99; 32], FP_B, FP_A);
    assert_eq!(
        verify_hello(&new_b.hello, &old_a, &alice.pin()),
        Ok(()),
        "the old Hello alone is a valid Hello"
    );
    assert_eq!(
        verify_proof(&new_b.hello, &old_a.hello, &old_proof, &alice.pin()),
        Err(HelloError::BadSignature),
        "but nobody without alice's key can follow it with a Proof"
    );
}

#[test]
fn a_call_bind_verifies_for_its_call_and_session_and_no_other() {
    let (alice, mallory) = (who(1), who(66));
    let call = [7; 16];
    let bind = make_call_bind(&alice.id, alice.account, 1, call, FP_A, FP_B);
    let bind = match open_frame(&chat_core::schema::pack(&Frame::CallBind(bind)).unwrap()).unwrap()
    {
        Frame::CallBind(b) => b,
        _ => panic!(),
    };
    // Bob: his certificate is B, the other side's is A.
    assert_eq!(
        verify_call_bind(&bind, &alice.pin(), &call, &FP_B, &FP_A),
        Ok(())
    );
    assert_eq!(
        verify_call_bind(&bind, &alice.pin(), &[8; 16], &FP_B, &FP_A),
        Err(HelloError::WrongCall)
    );
    // The media goes through somebody else's certificate.
    assert_eq!(
        verify_call_bind(&bind, &alice.pin(), &call, &FP_B, &FP_M1),
        Err(HelloError::WrongFingerprint)
    );
    assert_eq!(
        verify_call_bind(&bind, &alice.pin(), &call, &FP_M2, &FP_A),
        Err(HelloError::WrongFingerprint)
    );
    // Signed by somebody else, or altered.
    let forged = make_call_bind(&mallory.id, alice.account, 1, call, FP_A, FP_B);
    assert_eq!(
        verify_call_bind(&forged, &alice.pin(), &call, &FP_B, &FP_A),
        Err(HelloError::BadSignature)
    );
    assert_eq!(
        verify_call_bind(&bind, &mallory.pin(), &call, &FP_B, &FP_A),
        Err(HelloError::BadSignature)
    );
    let mut altered = bind.clone();
    altered.sig[5] ^= 1;
    assert_eq!(
        verify_call_bind(&altered, &alice.pin(), &call, &FP_B, &FP_A),
        Err(HelloError::BadSignature)
    );
}

// ------------------------------------------------------------------ parts

fn big_sealed(bytes: usize) -> Vec<u8> {
    let (alice, bob) = (who(1), who(2));
    let mut m = text(conv::dm(alice.account, bob.account), 1, "a file");
    if let Body::Text(t) = &mut m.body {
        t.attachments.push(Attachment {
            name: "f".into(),
            mime: "x/y".into(),
            bytes: vec![0x5C; bytes],
        });
    }
    wire::pack(
        &seal(
            &alice.id,
            alice.account,
            1,
            &[bob.pin(), alice.pin()],
            &m,
            &rnd(1),
        )
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn a_large_envelope_splits_into_frames_and_reassembles_in_any_order() {
    let whole = big_sealed(200_000);
    assert!(!wire::fits_frame(whole.len()));
    let parts = split(&whole, MAX_PART_BYTES).unwrap();
    assert!(parts.len() > 1 && parts.len() <= MAX_PARTS);
    // Each part is a frame within the frame limit, and survives it.
    let mut through: Vec<Part> = Vec::new();
    for p in &parts {
        let frame = chat_core::schema::pack(&Frame::Part(p.clone())).unwrap();
        assert!(frame.len() <= MAX_FRAME);
        match open_frame(&frame).unwrap() {
            Frame::Part(p) => through.push(p),
            _ => panic!(),
        }
    }
    // In order.
    let mut a = Assembler::new(4);
    let mut out = None;
    for p in through.clone() {
        assert!(out.is_none());
        out = a.push(p).unwrap();
    }
    assert_eq!(out.as_deref(), Some(&whole[..]));
    assert_eq!(a.pending(), 0);
    // Reversed, with every part sent twice.
    let mut out = None;
    for p in through.iter().rev() {
        let first = a.push(p.clone()).unwrap();
        if first.is_none() {
            assert_eq!(
                a.push(p.clone()).unwrap(),
                None,
                "a repeated part changes nothing"
            );
        }
        out = out.or(first);
    }
    assert_eq!(out.as_deref(), Some(&whole[..]));
    // The largest envelope there is fits the part count.
    assert!(split(&vec![1u8; MAX_SEALED], MAX_PART_BYTES).unwrap().len() <= MAX_PARTS);
}

#[test]
fn a_set_with_a_missing_part_never_completes_and_is_forgotten_for_newer_sets() {
    let whole = big_sealed(60_000);
    let parts = split(&whole, MAX_PART_BYTES).unwrap();
    let mut a = Assembler::new(2);
    for p in parts.iter().skip(1) {
        assert_eq!(a.push(p.clone()).unwrap(), None);
    }
    assert_eq!(a.pending(), 1);
    assert!(a.held_bytes() > 0);
    // Two other incomplete sets push it out: at most two are held.
    for n in 0..2u8 {
        let other = split(&vec![n; 40_000], MAX_PART_BYTES).unwrap();
        assert_eq!(a.push(other[0].clone()).unwrap(), None);
        assert!(a.pending() <= 2);
    }
    // Its missing part now starts a set of one, which does not complete.
    assert_eq!(a.push(parts[0].clone()).unwrap(), None);
    assert_eq!(a.pending(), 2);
    a.clear();
    assert_eq!((a.pending(), a.held_bytes()), (0, 0));
}

#[test]
fn parts_over_the_caps_or_inconsistent_are_refused() {
    assert_eq!(
        split(&vec![0u8; MAX_SEALED + 1], MAX_PART_BYTES),
        Err(PartError::TooLarge)
    );
    assert_eq!(
        split(&vec![0u8; 33 * 1000], 1000),
        Err(PartError::TooLarge),
        "more than 32 parts"
    );
    assert_eq!(
        split(&[1, 2, 3], MAX_PART_BYTES + 1),
        Err(PartError::Malformed)
    );
    assert_eq!(split(&[1, 2, 3], 0), Err(PartError::Malformed));
    assert_eq!(split(&[], 10), Err(PartError::Malformed));

    let mut a = Assembler::new(2);
    let id = [1; 16];
    let part = |index, count, len: usize| Part {
        id,
        index,
        count,
        bytes: vec![7; len],
    };
    assert_eq!(a.push(part(0, 0, 10)), Err(PartError::Malformed));
    assert_eq!(a.push(part(0, 33, 10)), Err(PartError::Malformed));
    assert_eq!(a.push(part(5, 5, 10)), Err(PartError::Malformed));
    assert_eq!(a.push(part(0, 2, 0)), Err(PartError::Malformed));
    assert_eq!(
        a.push(part(0, 2, MAX_PART_BYTES + 1)),
        Err(PartError::Malformed)
    );
    assert_eq!(a.pending(), 0, "a refused part holds nothing");
    // A part that disagrees with its set on the count.
    assert_eq!(a.push(part(0, 3, 10)), Ok(None));
    assert_eq!(a.push(part(1, 4, 10)), Err(PartError::Malformed));
    // A complete set that is not what its id names.
    let mut a = Assembler::new(2);
    assert_eq!(a.push(part(0, 2, 10)), Ok(None));
    assert_eq!(a.push(part(1, 2, 10)), Err(PartError::BadDigest));
    assert_eq!(a.pending(), 0);
    // 32 full parts would be 512 000 bytes: the set is dropped at the cap.
    let mut a = Assembler::new(2);
    let mut refused = None;
    for i in 0..32u16 {
        if let Err(e) = a.push(part(i, 32, MAX_PART_BYTES)) {
            refused = Some((i, e));
            break;
        }
        assert!(a.held_bytes() <= MAX_SEALED);
    }
    assert_eq!(refused, Some((16, PartError::TooLarge)));
    assert_eq!(a.pending(), 0);
    assert_eq!(part_id(b"abc"), part_id(b"abc"));
}

#[test]
fn an_introduction_larger_than_a_signal_goes_through_in_signal_sized_parts() {
    let whole = big_sealed(3000);
    let parts = split(&whole, SIGNAL_PART_BYTES).unwrap();
    assert!(parts.len() >= 2);
    let mut a = Assembler::new(4);
    let mut out = None;
    for p in parts {
        let data = chat_core::schema::pack(&Frame::Part(p)).unwrap();
        assert!(data.len() <= MAX_SIGNAL, "{} bytes", data.len());
        let Frame::Part(p) = open_frame(&data).unwrap() else {
            panic!()
        };
        out = a.push(p).unwrap();
    }
    assert_eq!(out, Some(whole));
}

// --------------------------------------------------------- reconciliation

fn ids(range: std::ops::Range<u32>) -> Vec<[u8; 16]> {
    range
        .map(|n| {
            let mut id = [0u8; 16];
            id[..4].copy_from_slice(&n.to_be_bytes());
            id[4..8].copy_from_slice(&n.wrapping_mul(2654435761).to_le_bytes());
            id
        })
        .collect()
}

#[test]
fn equal_sets_have_equal_summaries_whatever_the_order_and_different_sets_do_not() {
    let space = Space {
        kind: SPACE_MESSAGES,
        conv: [3; 16],
    };
    let a = ids(0..500);
    let mut shuffled = a.clone();
    shuffled.reverse();
    shuffled.swap(3, 77);
    assert_eq!(recon::summary(space, &a), recon::summary(space, &shuffled));
    assert!(recon::matches(&recon::summary(space, &a), &shuffled));
    assert!(!recon::matches(&recon::summary(space, &a), &a[1..]));
    let mut other = a.clone();
    other[10][15] ^= 1;
    assert!(!recon::matches(&recon::summary(space, &a), &other));
    assert_eq!(recon::summary(space, &[]).count, 0);
}

#[test]
fn two_devices_end_with_the_union_after_summary_have_and_want() {
    let space = Space {
        kind: SPACE_MESSAGES,
        conv: [3; 16],
    };
    // Each has 2500 ids; 2000 in common.
    let mut one = ids(0..2500);
    let mut two = ids(500..3000);
    assert!(!recon::matches(&recon::summary(space, &one), &two));

    // Each sends its list as frames; each frame is within the frame limit.
    let exchange = |mine: &[[u8; 16]], theirs: &[[u8; 16]]| {
        let mut collector = Collector::new();
        let mut whole = None;
        for have in recon::have_frames(space, theirs) {
            let bytes = chat_core::schema::pack(&Frame::Have(have)).unwrap();
            assert!(bytes.len() <= MAX_FRAME);
            let Frame::Have(have) = open_frame(&bytes).unwrap() else {
                panic!()
            };
            assert!(whole.is_none());
            whole = collector.push(have).unwrap();
        }
        let (s, list) = whole.unwrap();
        assert_eq!(s, space);
        recon::diff(mine, &list)
    };
    let d1 = exchange(&one, &two);
    let d2 = exchange(&two, &one);
    assert_eq!(d1.want.len(), 500);
    assert_eq!(d1.push.len(), 500);
    assert_eq!(d1.want, d2.push);
    assert_eq!(d2.want, d1.push);
    for want in recon::want_frames(space, &d1.want) {
        assert!(
            chat_core::schema::pack(&Frame::Want(want.clone()))
                .unwrap()
                .len()
                <= MAX_FRAME
        );
        one.extend_from_slice(&want.ids);
    }
    two.extend_from_slice(&d2.want);
    assert!(recon::matches(&recon::summary(space, &one), &two));
    assert_eq!(one.len(), 3000);
}

#[test]
fn a_list_is_capped_at_the_4096_newest_and_a_collector_refuses_more() {
    let space = Space {
        kind: SPACE_MESSAGES,
        conv: [3; 16],
    };
    let many = ids(0..5000);
    let frames = recon::have_frames(space, &many);
    assert_eq!(
        frames.iter().map(|f| f.ids.len()).sum::<usize>(),
        MAX_RECON_IDS
    );
    assert!(frames.iter().all(|f| f.ids.len() <= MAX_IDS_PER_FRAME));
    assert_eq!(frames.iter().filter(|f| !f.more).count(), 1);
    assert!(!frames.last().unwrap().more);
    assert_eq!(frames[0].ids[0], many[0], "newest first");
    // An empty set is one empty, final frame.
    let empty = recon::have_frames(space, &[]);
    assert_eq!(
        empty,
        vec![Have {
            space,
            more: false,
            ids: vec![]
        }]
    );
    // A peer that never ends its list.
    let mut c = Collector::new();
    let mut result = Ok(None);
    for _ in 0..6 {
        result = c.push(Have {
            space,
            more: true,
            ids: ids(0..1000),
        });
        if result.is_err() {
            break;
        }
    }
    assert_eq!(result, Err(ReconError::TooMany));
    // A list of another space starts anew.
    let other = Space {
        kind: SPACE_MESSAGES,
        conv: [4; 16],
    };
    let mut c = Collector::new();
    assert_eq!(
        c.push(Have {
            space,
            more: true,
            ids: ids(0..10)
        }),
        Ok(None)
    );
    assert_eq!(
        c.push(Have {
            space: other,
            more: false,
            ids: ids(0..3)
        }),
        Ok(Some((other, ids(0..3))))
    );
}

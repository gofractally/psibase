//! Sealing and opening over the keys seam (the double), the receive rules
//! of an opened mail, knocks and the channel handshake.

use mail_core::keys::double::{decap, sign, DoubleBoxes, DoubleKeys};
use mail_core::keys::{CONTEXT_HELLO, CONTEXT_INTRO, CONTEXT_KNOCK, CONTEXT_MAIL, CONTEXT_PROOF, CONTEXT_WELCOME};
use mail_core::seal::{self, OpenError, Random, SealError};
use mail_core::wire::{self, Hello, Knock, Mail, Proof, SealedMail, Welcome};

fn keys(account: &str) -> DoubleKeys {
    DoubleKeys { account: account.into(), version: 1 }
}

fn random(n: u8) -> Random {
    Random { content_key: [n; 32], nonce: [n; 12], ephemeral: [n.wrapping_add(1); 32] }
}

fn mail() -> Mail {
    Mail { id: [5; 16], sent_ms: 1000, expires_s: 99, from: "alice".into(), to: vec!["bob".into()], cc: vec!["carol".into()], subject: "Lunch on Thursday?".into(), body: "Are you free around noon?".into(), ..Mail::default() }
}

fn sealed_to(readers: &[&str], mail: &Mail, n: u8) -> SealedMail {
    let all: Vec<DoubleKeys> = readers.iter().map(|r| keys(r)).collect();
    let readers: Vec<(&str, &dyn mail_core::keys::PeerKeys)> = readers.iter().zip(&all).map(|(name, keys)| (*name, keys as _)).collect();
    let unsigned = seal::seal(CONTEXT_MAIL, "alice", 1, &readers, &wire::pack(mail, wire::MAX_MAIL).unwrap(), &random(n), true).unwrap();
    let signature = sign("alice", 1, CONTEXT_MAIL, &unsigned.digest);
    unsigned.signed(signature)
}

/// What a reader's device does: its slot, the vault's secret for it, the content, the mail held to the envelope.
fn open_as(sealed: &SealedMail, me: &str) -> Result<Mail, OpenError> {
    let (eph, slot) = seal::slot_of(sealed, me, &DoubleBoxes)?;
    let secret = decap(me, slot.version, &eph, CONTEXT_MAIL);
    let plain = seal::open(CONTEXT_MAIL, sealed, me, &secret, &DoubleBoxes)?;
    seal::mail_of(sealed, me, &plain)
}

#[test]
fn every_reader_opens_the_same_mail_and_nobody_else_does() {
    let sealed = sealed_to(&["bob", "carol", "alice"], &mail(), 1);
    assert!(seal::verify(&sealed, &keys("alice"), CONTEXT_MAIL));
    for reader in ["bob", "carol", "alice"] {
        assert_eq!(open_as(&sealed, reader).unwrap(), mail());
    }
    assert_eq!(open_as(&sealed, "mallory"), Err(OpenError::NotForYou));
    // Each slot has a one-time key of its own.
    let ephs: Vec<Vec<u8>> = sealed.header.slots.iter().map(|slot| slot.boxed[..33].to_vec()).collect();
    assert!(ephs[0] != ephs[1] && ephs[1] != ephs[2]);
    // The content is not in the envelope.
    let packed = wire::pack(&sealed, wire::MAX_SEALED).unwrap();
    assert!(!packed.windows(5).any(|w| w == b"Lunch") && !packed.windows(4).any(|w| w == b"noon"));
    // The pssz goes round, and its content id is of the bytes.
    assert_eq!(wire::unpack::<SealedMail>(&packed, wire::MAX_SEALED).unwrap(), sealed);
    assert_ne!(seal::cid(&packed), seal::cid(&wire::pack(&sealed_to(&["bob", "carol", "alice"], &mail(), 2), wire::MAX_SEALED).unwrap()));
}

#[test]
fn a_changed_envelope_does_not_verify_or_does_not_open() {
    let sealed = sealed_to(&["bob", "alice"], &mail(), 1);
    let mut text = sealed.clone();
    text.text[0] ^= 1;
    assert!(!seal::verify(&text, &keys("alice"), CONTEXT_MAIL));
    assert_eq!(open_as(&text, "bob"), Err(OpenError::Content));

    // A slot moved in from another envelope: the header is the content's AAD.
    let other = sealed_to(&["bob", "alice"], &mail(), 2);
    let mut moved = sealed.clone();
    moved.header.slots[0] = other.header.slots[0].clone();
    assert!(!seal::verify(&moved, &keys("alice"), CONTEXT_MAIL));
    assert!(open_as(&moved, "bob").is_err());

    // Signed by somebody else, or said to be from somebody else.
    let mut forged = sealed.clone();
    forged.sig = sign("mallory", 1, CONTEXT_MAIL, &seal::digest(&forged));
    assert!(!seal::verify(&forged, &keys("alice"), CONTEXT_MAIL));
    let mut renamed = sealed.clone();
    renamed.header.from = "mallory".into();
    assert!(!seal::verify(&renamed, &keys("mallory"), CONTEXT_MAIL));
    // The sender's keys at another version than the envelope names.
    assert!(!seal::verify(&sealed, &DoubleKeys { account: "alice".into(), version: 2 }, CONTEXT_MAIL));
    // The wrong secret, and a slot that is no box.
    assert_eq!(seal::open(CONTEXT_MAIL, &sealed, "bob", &[0; 32], &DoubleBoxes), Err(OpenError::Slot));
    let mut short = sealed.clone();
    short.header.slots[0].boxed.truncate(10);
    assert_eq!(seal::slot_of(&short, "bob", &DoubleBoxes).map(|_| ()), Err(OpenError::Slot));
    // Sealed as one kind of message, it is not another.
    let (eph, slot) = seal::slot_of(&sealed, "bob", &DoubleBoxes).unwrap();
    assert_eq!(seal::open(CONTEXT_INTRO, &sealed, "bob", &decap("bob", slot.version, &eph, CONTEXT_INTRO), &DoubleBoxes), Err(OpenError::Slot));
    assert!(!seal::verify(&sealed, &keys("alice"), CONTEXT_INTRO));
}

#[test]
fn the_mail_inside_is_held_to_its_envelope() {
    // The mail says another sender than the envelope.
    let mut lying = mail();
    lying.from = "dave".into();
    assert_eq!(open_as(&sealed_to(&["bob", "alice"], &lying, 1), "bob"), Err(OpenError::From));
    // A reader with a slot that the mail does not name, among other readers: refused.
    assert_eq!(open_as(&sealed_to(&["bob", "carol", "erin", "alice"], &mail(), 1), "erin"), Err(OpenError::NotAddressed));
    // A blind copy: an envelope of the reader's own (and the sender's slot). It opens, and names no bcc.
    let blind = sealed_to(&["erin", "alice"], &mail(), 3);
    let opened = open_as(&blind, "erin").unwrap();
    assert!(opened.bcc.is_empty() && !opened.recipients().any(|to| to == "erin"));
    // The sender's own copy lists the blind copies, and its other devices open it.
    let mut own = mail();
    own.bcc = vec!["erin".into()];
    assert_eq!(open_as(&sealed_to(&["alice"], &own, 4), "alice").unwrap().bcc, ["erin"]);
}

#[test]
fn sealing_refuses_nobody_twice_and_too_many() {
    let plain = wire::pack(&mail(), wire::MAX_MAIL).unwrap();
    let bob = keys("bob");
    assert_eq!(seal::seal(CONTEXT_MAIL, "alice", 1, &[], &plain, &random(1), true).unwrap_err(), SealError::NoReader);
    assert_eq!(seal::seal(CONTEXT_MAIL, "alice", 1, &[("bob", &bob), ("bob", &bob)], &plain, &random(1), true).unwrap_err(), SealError::Twice);
    let names: Vec<String> = (0..40).map(|n| format!("reader{n}")).collect();
    let all: Vec<DoubleKeys> = names.iter().map(|n| keys(n)).collect();
    let many: Vec<(&str, &dyn mail_core::keys::PeerKeys)> = names.iter().zip(&all).map(|(n, k)| (n.as_str(), k as _)).collect();
    assert_eq!(seal::seal(CONTEXT_MAIL, "alice", 1, &many, &plain, &random(1), true).unwrap_err(), SealError::TooManyReaders);
}

#[test]
fn a_mail_is_checked_for_what_the_derives_do_not_bound() {
    use mail_core::wire::MailError;
    assert_eq!(mail().check(), Ok(()));
    let with = |change: fn(&mut Mail)| {
        let mut m = mail();
        change(&mut m);
        m.check()
    };
    assert_eq!(with(|m| (m.to.clear(), m.cc.clear()).0), Err(MailError::NoRecipient));
    assert_eq!(with(|m| m.cc.push("bob".into())), Err(MailError::Twice("bob".into())));
    assert_eq!(with(|m| m.to.push("Not An Address".into())), Err(MailError::Address("Not An Address".into())));
    assert_eq!(with(|m| m.to.push("Bob2".into())), Err(MailError::Address("Bob2".into())), "an address is written one way");
    assert_eq!(with(|m| m.to.push("erin@far.example".into())), Ok(()));
    assert_eq!(with(|m| m.subject = "a\nb".into()), Err(MailError::Subject));
    assert_eq!(with(|m| m.to = (0..33).map(|n| format!("r{n}")).collect()), Err(MailError::TooManyRecipients));
    assert_eq!(with(|m| m.attachments.push(wire::Attachment { name: "a.txt".into(), size: 5, chunks: vec![], ..Default::default() })), Err(MailError::Attachment));
    assert_eq!(with(|m| m.attachments.push(wire::Attachment { name: "a.txt".into(), size: 5, chunks: vec![[1; 32]], ..Default::default() })), Ok(()));
    assert_eq!(with(|m| m.attachments.push(wire::Attachment { name: "../a".into(), size: 5, chunks: vec![[1; 32]], ..Default::default() })), Err(MailError::Attachment));
    // What is over a bound does not unpack at all.
    let mut long = mail();
    long.subject = "x".repeat(251);
    assert!(wire::unpack::<Mail>(&psio::to_pssz(&long), wire::MAX_MAIL).is_err());
}

#[test]
fn a_knock_says_who_and_when_and_nothing_else_and_only_its_welcome_answers_it() {
    let mut knock = Knock { from: "alice".into(), from_version: 1, to: "bob".into(), at_ms: 50_000, nonce: [3; 16], sig: vec![] };
    knock.sig = sign("alice", 1, CONTEXT_KNOCK, &seal::knock_digest(&knock));
    assert!(seal::verify_knock(&knock, "bob", &keys("alice"), 60_000));
    assert!(!seal::verify_knock(&knock, "carol", &keys("alice"), 60_000), "not for carol");
    assert!(!seal::verify_knock(&knock, "bob", &keys("alice"), 50_000 + seal::KNOCK_WINDOW_MS + 1), "an old one, played again");
    assert!(!seal::verify_knock(&knock, "bob", &keys("mallory"), 60_000));
    let mut renamed = knock.clone();
    renamed.from = "mallory".into();
    assert!(!seal::verify_knock(&renamed, "bob", &keys("mallory"), 60_000));
    assert!(wire::pack(&knock, 256).unwrap().len() < 160);

    let mut welcome = Welcome { from: "bob".into(), from_version: 1, to: "alice".into(), nonce: knock.nonce, at_ms: 61_000, sig: vec![] };
    welcome.sig = sign("bob", 1, CONTEXT_WELCOME, &seal::welcome_digest(&welcome));
    assert!(seal::verify_welcome(&welcome, &knock, &keys("bob")));
    let other = Knock { nonce: [4; 16], ..knock.clone() };
    assert!(!seal::verify_welcome(&welcome, &other, &keys("bob")), "the answer to another knock");
    assert!(!seal::verify_welcome(&welcome, &knock, &keys("mallory")));
}

#[test]
fn a_channel_is_verified_only_between_the_two_ends_of_one_dtls_session() {
    let (fp_a, fp_b) = ([1u8; 32], [2u8; 32]);
    let hello = |account: &str, device: u8, local: [u8; 32], remote: [u8; 32]| {
        let mut hello = Hello { account: account.into(), version: 1, device: [device; 16], nonce: [device; 32], fp_local: local, fp_remote: remote, sig: vec![] };
        hello.sig = sign(account, 1, CONTEXT_HELLO, &seal::hello_digest(&hello));
        hello
    };
    let (alice, bob) = (hello("alice", 1, fp_a, fp_b), hello("bob", 2, fp_b, fp_a));
    // Bob's side sees fp_b as local and fp_a as remote.
    assert!(seal::verify_hello(&alice, &keys("alice"), &fp_b, &fp_a));
    assert!(seal::verify_hello(&bob, &keys("bob"), &fp_a, &fp_b));
    // The same hello carried into another session (somebody in the middle) is not taken.
    assert!(!seal::verify_hello(&alice, &keys("alice"), &fp_b, &[9; 32]));
    assert!(!seal::verify_hello(&alice, &keys("mallory"), &fp_b, &fp_a));
    let proof = Proof { sig: sign("alice", 1, CONTEXT_PROOF, &seal::proof_digest(&alice, &bob)) };
    assert!(seal::verify_proof(&proof, &alice, &bob, &keys("alice")));
    assert!(!seal::verify_proof(&proof, &bob, &alice, &keys("alice")), "the other way round");
    assert!(!seal::verify_proof(&proof, &alice, &bob, &keys("bob")));
}

#[test]
fn what_is_sealed_is_compressed_first_and_a_bomb_is_refused_at_the_bound() {
    // A long message of words: what the chain keeps is well under half of it, and every reader gets it whole.
    let mut long = mail();
    long.body = "The council passed the budget that nobody expected, and we need the figures before then. ".repeat(600);
    let packed = wire::pack(&long, wire::MAX_MAIL).unwrap();
    let sealed = sealed_to(&["bob", "alice"], &long, 3);
    assert!(sealed.text.len() * 10 < packed.len(), "{} of {}", sealed.text.len(), packed.len());
    assert_eq!(open_as(&sealed, "bob").unwrap(), long);
    // A short one does not grow by more than a few bytes.
    let short = wire::pack(&mail(), wire::MAX_MAIL).unwrap();
    assert!(sealed_to(&["bob"], &mail(), 4).text.len() <= short.len().max(256) + 16 + 8);
    // THE MEASUREMENT (cargo test -p mail-core --test seal -- --nocapture): the bytes of an envelope's sealed text
    // (what the chain keeps, beside a header that is the same either way) for the three bodies e2e/sizes.mjs sends.
    let words = "the meeting on Friday is moved to noon because council passed a budget that nobody expected and we need figures before then please confirm".split(' ').collect::<Vec<_>>();
    let text = |bytes: usize| {
        let (mut out, mut n) = (String::new(), 7u64);
        while out.len() < bytes {
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            out.push_str(words[(n >> 33) as usize % words.len()]);
            out.push(if (n >> 20) % 11 == 0 { '\n' } else { ' ' });
        }
        out.truncate(bytes);
        out
    };
    for body in ["Are you free at noon?".to_string(), text(4000), text(60000)] {
        let one = Mail { subject: "Size".into(), body, ..mail() };
        let before = wire::pack(&one, wire::MAX_MAIL).unwrap().len() + 16;
        let after = sealed_to(&["bob", "alice"], &one, 6).text.len();
        println!("a body of {} bytes: sealed text {before} bytes uncompressed (schema 1), {after} bytes compressed and padded (schema 4)", one.body.len());
        assert!(after <= before.max(256) + 16 + 8);
        assert_eq!(after - 16, mail_core::pack::bucket(after - 16), "the sealed text is a bucket and the seal's 16 bytes");
    }
    // Nobody seals what a reader would refuse (megabytes of nothing in a few dozen bytes): the bound on opening
    // is tested where the bytes can be made by hand (pack.rs).
    let all = [keys("bob")];
    let readers: Vec<(&str, &dyn mail_core::keys::PeerKeys)> = vec![("bob", &all[0] as _)];
    assert_eq!(seal::seal(CONTEXT_MAIL, "alice", 1, &readers, &vec![0u8; 8 << 20], &random(5), true).err(), Some(SealError::TooLarge));
}

#[test]
fn the_length_of_what_is_sealed_says_only_the_bucket() {
    // Messages of many different lengths: the sealed text has few lengths, each a bucket of the ladder plus the
    // seal's 16 bytes, and messages that differ by a word are as long as each other.
    let noise = |n: usize, seed: u64| {
        let mut x = seed;
        (0..n).map(|_| { x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); char::from(b'a' + ((x >> 40) % 26) as u8) }).collect::<String>()
    };
    let length = |body: String| sealed_to(&["bob"], &Mail { body, ..mail() }, 8).text.len();
    let mut seen = std::collections::BTreeSet::new();
    for n in 0..120 {
        let sealed = length(noise(n, 1));
        assert_eq!(sealed - 16, mail_core::pack::bucket(sealed - 16));
        seen.insert(sealed);
    }
    assert!(seen.len() <= 2, "120 short messages of different lengths have at most two lengths sealed: {seen:?}");
    assert_eq!(length("Yes.".into()), length("No, never, not on any account.".into()));
    // A long one: within 1/16 above, and the same as a neighbour's.
    let (a, b) = (length(noise(20_000, 2)), length(noise(20_010, 3)));
    assert_eq!(a, b);
    // Padding that is not exactly the ladder's is not opened (a sender cannot signal in it).
    let mut sealed = sealed_to(&["bob"], &mail(), 9);
    assert_eq!(open_as(&sealed, "bob").unwrap(), mail());
    sealed.text.push(0);
    assert!(open_as(&sealed, "bob").is_err());
}

#[test]
fn a_sender_may_show_the_length_and_every_reader_opens_either() {
    let all = [keys("bob")];
    let readers: Vec<(&str, &dyn mail_core::keys::PeerKeys)> = vec![("bob", &all[0] as _)];
    let plain = wire::pack(&mail(), wire::MAX_MAIL).unwrap();
    let sealed = |hidden: bool| {
        let unsigned = seal::seal(CONTEXT_MAIL, "alice", 1, &readers, &plain, &random(11), hidden).unwrap();
        let signature = sign("alice", 1, CONTEXT_MAIL, &unsigned.digest);
        unsigned.signed(signature)
    };
    let (hidden, shown) = (sealed(true), sealed(false));
    // SHOWN is exactly the count, the compressed bytes and the seal's 16: nothing more is stored.
    let compressed = mail_core::pack::squeeze(&plain).unwrap().len();
    assert_eq!(shown.text.len(), 4 + compressed + 16);
    assert_eq!(hidden.text.len(), mail_core::pack::bucket(4 + compressed) + 16);
    assert!(shown.text.len() < hidden.text.len());
    assert_eq!(open_as(&hidden, "bob").unwrap(), mail());
    assert_eq!(open_as(&shown, "bob").unwrap(), mail());
}

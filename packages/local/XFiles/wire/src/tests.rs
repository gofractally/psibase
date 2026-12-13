use super::*;

const CHAIN: [u8; 32] = [9u8; 32];
const NOW: u64 = 1_800_000_000_000;

/// A vault for tests: the account's signing secret and public key in `app`.
fn vault(seed: u8, account: &str, app: &str) -> ([u8; 32], [u8; 33]) {
    let account = number_of(account).unwrap();
    let app = number_of(app).unwrap();
    let root = keys::root_private(&[seed; 32], &CHAIN, account, keys::KIND_SIG).unwrap();
    (keys::app_private(&root, app).unwrap(), keys::app_public(&root.public().unwrap(), app).unwrap())
}

fn scope(account: &str, app: &str) -> keys::Scope {
    keys::Scope { chain_id: CHAIN, account: number_of(account).unwrap(), app: number_of(app).unwrap() }
}

fn session(host: &str, domain: &str, expires_ms: u64) -> Session {
    Session { host: host.into(), domain: domain.into(), account: "alice".into(), app: "ipfs".into(), expires_ms, host_nonce: vec![5; 16] }
}

fn signed_session(s: Session, secret: &[u8; 32]) -> SessionRequest {
    let signature = keys::sign_for(secret, &scope(&s.account, &s.app), context::SESSION, &session_digest(&s)).unwrap().to_vec();
    SessionRequest { session: s, signature }
}

#[test]
fn content_ids() {
    let cid = cid_bytes(CODEC_RAW, &sha256(b"hello x-ipfs"));
    assert_eq!(cid_text(&cid), "bafkreiegmxeeukxvay443upqezhyjl33gocbbvrm2yjqbg3wv73yifbkei");
    assert_eq!(cid_from_text(&cid_text(&cid)).unwrap(), cid);
    assert_eq!(cid_parts(&cid).unwrap().0, CODEC_RAW);
    for bad in ["", "b", "bafkrei", "Bafkreiegmxeeukxvay443upqezhyjl33gocbbvrm2yjqbg3wv73yifbkei", "bafkreiegmxeeukxvay443upqezhyjl33gocbbvrm2yjqbg3wv73yifbke1", "QmYwAPJzv5CZsnA625s3Xf2nemtYgPpHdWEz79ojWnPbdG"] {
        assert!(cid_from_text(bad).is_none(), "{bad}");
    }
    assert!(cid_parts(&[1, 0x71, 0x12, 0x20].iter().copied().chain([0u8; 32]).collect::<Vec<_>>()).is_none(), "another codec");
    assert_eq!(from_hex(&hex(&cid)).unwrap(), cid);
    assert!(from_hex("0G").is_none() && from_hex("abc").is_none() && from_hex("AB").is_none());
}

#[test]
fn a_challenge_is_answered_only_by_the_key_on_chain() {
    let secret = [3u8; 32];
    let key = host_public(&secret).unwrap();
    let nonce = vec![1u8; 32];
    let signed = ChallengeSigned { account: "hosta".into(), domain: "a.example".into(), time_ms: NOW, nonce: nonce.clone(), host_nonce: vec![5; 16] };
    let answer = ChallengeAnswer { signature: host_sign(&secret, &challenge_digest(&signed)).unwrap(), signed };
    assert_eq!(check_challenge(&answer, "hosta", "a.example", &key, &nonce, NOW + 1000), Ok(()));

    // Another account's row, another domain, another question, another time, no key, another key.
    assert!(check_challenge(&answer, "hostb", "a.example", &key, &nonce, NOW).unwrap_err().contains("another account"));
    assert!(check_challenge(&answer, "hosta", "b.example", &key, &nonce, NOW).unwrap_err().contains("another domain"));
    assert!(check_challenge(&answer, "hosta", "a.example", &key, &[2u8; 32], NOW).unwrap_err().contains("this question"));
    assert!(check_challenge(&answer, "hosta", "a.example", &key, &nonce, NOW + CLOCK_SKEW_MS + 1).unwrap_err().contains("not of now"));
    assert!(check_challenge(&answer, "hosta", "a.example", &[], &nonce, NOW).unwrap_err().contains("no key"));
    let other = host_public(&[4u8; 32]).unwrap();
    assert!(check_challenge(&answer, "hosta", "a.example", &other, &nonce, NOW).unwrap_err().contains("does not hold the key"));

    // Somebody in the middle that changes a signed field, or relays an answer made for another domain.
    let mut moved = answer.clone();
    moved.signed.domain = "evil.example".into();
    assert!(check_challenge(&moved, "hosta", "evil.example", &key, &nonce, NOW).is_err());
    let mut later = answer.clone();
    later.signed.time_ms += 1;
    assert!(check_challenge(&later, "hosta", "a.example", &key, &nonce, NOW).is_err());
    // A signature with a high s is not taken.
    assert!(!host_verify(&key, &challenge_digest(&answer.signed), &[0xffu8; 64]));
}

#[test]
fn a_session_statement_is_for_one_host_and_one_hour() {
    let (secret, key) = vault(1, "alice", "ipfs");
    let request = signed_session(session("hosta", "a.example", NOW + 10 * 60 * 1000), &secret);
    assert_eq!(check_session(&request, "hosta", "a.example", &CHAIN, &key, NOW), Ok(()));

    // HOST B IS HANDED THE STATEMENT MADE FOR HOST A: refused, whatever its domain.
    assert!(check_session(&request, "hostb", "b.example", &CHAIN, &key, NOW).unwrap_err().contains("another host"));
    assert!(check_session(&request, "hostb", "a.example", &CHAIN, &key, NOW).unwrap_err().contains("another host"));
    assert!(check_session(&request, "hosta", "b.example", &CHAIN, &key, NOW).unwrap_err().contains("another host"));
    // Rewritten for host B: the signature no longer holds.
    let mut rewritten = request.clone();
    rewritten.session.host = "hostb".into();
    rewritten.session.domain = "b.example".into();
    assert!(check_session(&rewritten, "hostb", "b.example", &CHAIN, &key, NOW).unwrap_err().contains("not signed"));

    // Expired; and one that would last too long.
    assert!(check_session(&request, "hosta", "a.example", &CHAIN, &key, NOW + 10 * 60 * 1000).unwrap_err().contains("expired"));
    let long = signed_session(session("hosta", "a.example", NOW + MAX_SESSION_MS + CLOCK_SKEW_MS + 1), &secret);
    assert!(check_session(&long, "hosta", "a.example", &CHAIN, &key, NOW).unwrap_err().contains("at most an hour"));

    // Another network, another account's key, the same account's key in ANOTHER APP.
    assert!(check_session(&request, "hosta", "a.example", &[8u8; 32], &key, NOW).is_err());
    assert!(check_session(&request, "hosta", "a.example", &CHAIN, &vault(2, "alice", "ipfs").1, NOW).is_err());
    let (chat_secret, _) = vault(1, "alice", "chat");
    let by_chat = signed_session(session("hosta", "a.example", NOW + 1000), &chat_secret);
    assert!(check_session(&by_chat, "hosta", "a.example", &CHAIN, &key, NOW).is_err(), "the chat key signed a statement that says ipfs");

    // A signature made for a ROOT UPDATE is no session statement, and the other way round: the contexts differ.
    let s = session("hosta", "a.example", NOW + 1000);
    let as_root = keys::sign_for(&secret, &scope("alice", "ipfs"), context::ROOT, &session_digest(&s)).unwrap().to_vec();
    assert!(check_session(&SessionRequest { session: s, signature: as_root }, "hosta", "a.example", &CHAIN, &key, NOW).is_err());
}

fn root(sequence: u64, previous: [u8; 32], cid: &[u8]) -> Root {
    Root { account: "alice".into(), app: "ipfs".into(), host: "hosta".into(), domain: "a.example".into(), root: cid.to_vec(), sequence, bytes: 10, files: 1, time_ms: NOW, previous: previous.to_vec() }
}

fn signed_root(r: Root, secret: &[u8; 32]) -> RootUpdate {
    let signature = keys::sign_for(secret, &scope(&r.account, &r.app), context::ROOT, &root_digest(&r)).unwrap().to_vec();
    RootUpdate { root: r, signature }
}

#[test]
fn root_updates_follow_each_other_and_both_sign() {
    let (secret, key) = vault(1, "alice", "ipfs");
    let host_secret = [3u8; 32];
    let host_key = host_public(&host_secret).unwrap();
    let cid = cid_bytes(CODEC_RAW, &[7u8; 32]);
    let check = |u: &RootUpdate, last: Option<&Root>| check_root(u, last, "hosta", "a.example", "alice", "ipfs", &CHAIN, &key);

    let first = signed_root(root(1, [0; 32], &cid), &secret);
    assert_eq!(check(&first, None), Ok(()));
    assert!(check(&signed_root(root(2, [0; 32], &cid), &secret), None).unwrap_err().contains("not the next"));
    assert!(check(&signed_root(root(1, [1; 32], &cid), &secret), None).unwrap_err().contains("does not follow"));
    assert!(check(&signed_root(root(1, [0; 32], &[1, 2, 3]), &secret), None).unwrap_err().contains("not a content id"));
    assert_eq!(check(&signed_root(root(1, [0; 32], &[]), &secret), None), Ok(()), "an empty root: no files");

    let second = signed_root(root(2, root_digest(&first.root), &cid), &secret);
    assert_eq!(check(&second, Some(&first.root)), Ok(()));
    // The same update again, or one that skips: refused (a replay changes nothing).
    assert!(check(&first, Some(&first.root)).unwrap_err().contains("not the next"));
    assert!(check(&second, Some(&second.root)).unwrap_err().contains("not the next"));

    // Another host, another account's session, another signer.
    assert!(check_root(&first, None, "hostb", "b.example", "alice", "ipfs", &CHAIN, &key).unwrap_err().contains("another host"));
    assert!(check_root(&first, None, "hosta", "a.example", "bob", "ipfs", &CHAIN, &key).unwrap_err().contains("another account"));
    assert!(check_root(&first, None, "hosta", "a.example", "alice", "ipfs", &CHAIN, &vault(2, "alice", "ipfs").1).unwrap_err().contains("not signed"));

    // The host's answer.
    let ack = |u: &RootUpdate, time: u64, bytes: u64| RootAck { root: u.root.clone(), signature: u.signature.clone(), host_time_ms: time, host_bytes: bytes, host_signature: host_sign(&host_secret, &ack_digest(&u.root, &u.signature, time, bytes)).unwrap() };
    let taken = ack(&first, NOW + 5, 12);
    assert_eq!(check_ack(&taken, &first, &host_key), Ok(()));
    assert!(check_ack(&taken, &second, &host_key).unwrap_err().contains("another update"));
    assert!(check_ack(&taken, &first, &host_public(&[4u8; 32]).unwrap()).unwrap_err().contains("not by the key"));
    let mut forged = taken.clone();
    forged.host_bytes = 13;
    assert!(check_ack(&forged, &first, &host_key).is_err(), "what the host measured is under its signature");

    // Read back: both signatures hold; a root of another account, or one the account never signed, does not pass.
    let stored = |a: &RootAck, account: &str| check_stored_root(a, "hosta", "a.example", account, "ipfs", &CHAIN, &key, &host_key);
    assert_eq!(stored(&taken, "alice"), Ok(()));
    assert!(stored(&taken, "bob").unwrap_err().contains("another account"));
    let mut swapped = taken.clone();
    swapped.root.root = cid_bytes(CODEC_RAW, &[8u8; 32]);
    assert!(stored(&swapped, "alice").unwrap_err().contains("not signed by this account"));
}

#[test]
fn records_cross_as_they_were_packed() {
    let who = WhoAmI { version: VERSION, account: "hosta".into(), domains: vec!["a.example".into()], key: vec![2; 33], block: 7, block_ms: NOW };
    assert_eq!(psio::from_pssz::<WhoAmI>(&psio::to_pssz(&who)).unwrap(), who);
    let stats = Stats { account: "alice".into(), bytes: 5, byte_ms: 1 << 70, ..Default::default() };
    assert_eq!(psio::from_pssz::<Stats>(&psio::to_pssz(&stats)).unwrap(), stats);
}

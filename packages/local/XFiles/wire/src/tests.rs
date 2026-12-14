use super::*;

const CHAIN: [u8; 32] = [9u8; 32];
const NOW: u64 = 1_800_000_000_000;

/// A vault for tests: the account's signing secret and public key in `app`.
fn vault(seed: u8, account: &str, app: &str) -> ([u8; 32], [u8; 33]) {
    let account = number_of(account).unwrap();
    let app = number_of(app).unwrap();
    let root = keys::root_private(&[seed; 32], &CHAIN, account, keys::KIND_SIG).unwrap();
    (
        keys::app_private(&root, app).unwrap(),
        keys::app_public(&root.public().unwrap(), app).unwrap(),
    )
}

fn scope(account: &str, app: &str) -> keys::Scope {
    keys::Scope {
        chain_id: CHAIN,
        account: number_of(account).unwrap(),
        app: number_of(app).unwrap(),
    }
}

fn session(host: &str, domain: &str, expires_ms: u64) -> Session {
    Session {
        host: host.into(),
        domain: domain.into(),
        account: "alice".into(),
        app: "ipfs".into(),
        expires_ms,
        host_nonce: vec![5; 16],
    }
}

fn signed_session(s: Session, secret: &[u8; 32]) -> SessionRequest {
    let signature = keys::sign_for(
        secret,
        &scope(&s.account, &s.app),
        context::SESSION,
        &session_digest(&s),
    )
    .unwrap()
    .to_vec();
    SessionRequest {
        session: s,
        signature,
    }
}

#[test]
fn content_ids() {
    let cid = cid_bytes(CODEC_RAW, &sha256(b"hello x-ipfs"));
    assert_eq!(
        cid_text(&cid),
        "bafkreiegmxeeukxvay443upqezhyjl33gocbbvrm2yjqbg3wv73yifbkei"
    );
    assert_eq!(cid_from_text(&cid_text(&cid)).unwrap(), cid);
    assert_eq!(cid_parts(&cid).unwrap().0, CODEC_RAW);
    for bad in [
        "",
        "b",
        "bafkrei",
        "Bafkreiegmxeeukxvay443upqezhyjl33gocbbvrm2yjqbg3wv73yifbkei",
        "bafkreiegmxeeukxvay443upqezhyjl33gocbbvrm2yjqbg3wv73yifbke1",
        "QmYwAPJzv5CZsnA625s3Xf2nemtYgPpHdWEz79ojWnPbdG",
    ] {
        assert!(cid_from_text(bad).is_none(), "{bad}");
    }
    assert!(
        cid_parts(
            &[1, 0x71, 0x12, 0x20]
                .iter()
                .copied()
                .chain([0u8; 32])
                .collect::<Vec<_>>()
        )
        .is_none(),
        "another codec"
    );
    assert_eq!(from_hex(&hex(&cid)).unwrap(), cid);
    assert!(from_hex("0G").is_none() && from_hex("abc").is_none() && from_hex("AB").is_none());
}

#[test]
fn a_challenge_is_answered_only_by_the_key_on_chain() {
    let secret = [3u8; 32];
    let key = played::host_public(&secret).unwrap();
    let nonce = vec![1u8; 32];
    let signed = ChallengeSigned {
        account: "hosta".into(),
        domain: "a.example".into(),
        time_ms: NOW,
        nonce: nonce.clone(),
        host_nonce: vec![5; 16],
    };
    let answer = ChallengeAnswer {
        signature: played::host_sign(&secret, &challenge_digest(&signed)).unwrap(),
        signed,
    };
    assert_eq!(
        check_challenge(&answer, "hosta", "a.example", &key, &nonce, NOW + 1000),
        Ok(())
    );

    // Another account's row, another domain, another question, another time, no key, another key.
    assert!(
        check_challenge(&answer, "hostb", "a.example", &key, &nonce, NOW)
            .unwrap_err()
            .contains("another account")
    );
    assert!(
        check_challenge(&answer, "hosta", "b.example", &key, &nonce, NOW)
            .unwrap_err()
            .contains("another domain")
    );
    assert!(
        check_challenge(&answer, "hosta", "a.example", &key, &[2u8; 32], NOW)
            .unwrap_err()
            .contains("this question")
    );
    assert!(check_challenge(
        &answer,
        "hosta",
        "a.example",
        &key,
        &nonce,
        NOW + CLOCK_SKEW_MS + 1
    )
    .unwrap_err()
    .contains("not of now"));
    assert!(
        check_challenge(&answer, "hosta", "a.example", &[], &nonce, NOW)
            .unwrap_err()
            .contains("no key")
    );
    let other = played::host_public(&[4u8; 32]).unwrap();
    assert!(
        check_challenge(&answer, "hosta", "a.example", &other, &nonce, NOW)
            .unwrap_err()
            .contains("does not hold the key")
    );

    // Somebody in the middle that changes a signed field, or relays an answer made for another domain.
    let mut moved = answer.clone();
    moved.signed.domain = "evil.example".into();
    assert!(check_challenge(&moved, "hosta", "evil.example", &key, &nonce, NOW).is_err());
    let mut later = answer.clone();
    later.signed.time_ms += 1;
    assert!(check_challenge(&later, "hosta", "a.example", &key, &nonce, NOW).is_err());
    // A signature with a high s is not taken.
    assert!(!host_verify(
        &key,
        &challenge_digest(&answer.signed),
        &[0xffu8; 64]
    ));
}

#[test]
fn a_session_statement_is_for_one_host_and_one_hour() {
    let (secret, key) = vault(1, "alice", "ipfs");
    let request = signed_session(session("hosta", "a.example", NOW + 10 * 60 * 1000), &secret);
    assert_eq!(
        check_session(&request, "hosta", "a.example", &CHAIN, &key, NOW),
        Ok(())
    );

    // HOST B IS HANDED THE STATEMENT MADE FOR HOST A: refused, whatever its domain.
    assert!(
        check_session(&request, "hostb", "b.example", &CHAIN, &key, NOW)
            .unwrap_err()
            .contains("another host")
    );
    assert!(
        check_session(&request, "hostb", "a.example", &CHAIN, &key, NOW)
            .unwrap_err()
            .contains("another host")
    );
    assert!(
        check_session(&request, "hosta", "b.example", &CHAIN, &key, NOW)
            .unwrap_err()
            .contains("another host")
    );
    // Rewritten for host B: the signature no longer holds.
    let mut rewritten = request.clone();
    rewritten.session.host = "hostb".into();
    rewritten.session.domain = "b.example".into();
    assert!(
        check_session(&rewritten, "hostb", "b.example", &CHAIN, &key, NOW)
            .unwrap_err()
            .contains("not signed")
    );

    // Expired; and one that would last too long.
    assert!(check_session(
        &request,
        "hosta",
        "a.example",
        &CHAIN,
        &key,
        NOW + 10 * 60 * 1000
    )
    .unwrap_err()
    .contains("expired"));
    let long = signed_session(
        session(
            "hosta",
            "a.example",
            NOW + MAX_SESSION_MS + CLOCK_SKEW_MS + 1,
        ),
        &secret,
    );
    assert!(
        check_session(&long, "hosta", "a.example", &CHAIN, &key, NOW)
            .unwrap_err()
            .contains("at most an hour")
    );

    // Another network, another account's key, the same account's key in ANOTHER APP.
    assert!(check_session(&request, "hosta", "a.example", &[8u8; 32], &key, NOW).is_err());
    assert!(check_session(
        &request,
        "hosta",
        "a.example",
        &CHAIN,
        &vault(2, "alice", "ipfs").1,
        NOW
    )
    .is_err());
    let (chat_secret, _) = vault(1, "alice", "chat");
    let by_chat = signed_session(session("hosta", "a.example", NOW + 1000), &chat_secret);
    assert!(
        check_session(&by_chat, "hosta", "a.example", &CHAIN, &key, NOW).is_err(),
        "the chat key signed a statement that says ipfs"
    );

    // A signature made for a ROOT UPDATE is no session statement, and the other way round: the contexts differ.
    let s = session("hosta", "a.example", NOW + 1000);
    let as_root = keys::sign_for(
        &secret,
        &scope("alice", "ipfs"),
        context::ROOT,
        &session_digest(&s),
    )
    .unwrap()
    .to_vec();
    assert!(check_session(
        &SessionRequest {
            session: s,
            signature: as_root
        },
        "hosta",
        "a.example",
        &CHAIN,
        &key,
        NOW
    )
    .is_err());
}

fn root(sequence: u64, previous: [u8; 32], cid: &[u8]) -> Root {
    Root {
        account: "alice".into(),
        app: "ipfs".into(),
        host: "hosta".into(),
        domain: "a.example".into(),
        root: cid.to_vec(),
        sequence,
        bytes: 10,
        files: 1,
        time_ms: NOW,
        previous: previous.to_vec(),
        blocks: if cid.is_empty() { 0 } else { 1 },
        set: live::set_of(std::iter::once(&cid.to_vec()).filter(|cid| !cid.is_empty()))
            .unwrap_or([0; 32])
            .to_vec(),
        delta: live::delta_digest(&[], &[], &[]).to_vec(),
    }
}

fn signed_root(r: Root, secret: &[u8; 32]) -> RootOrder {
    let signature = keys::sign_for(
        secret,
        &scope(&r.account, &r.app),
        context::ROOT,
        &root_digest(&r),
    )
    .unwrap()
    .to_vec();
    RootOrder {
        root: r,
        adopt: Vec::new(),
        release: Vec::new(),
        share: Vec::new(),
        signature,
    }
}

#[test]
fn root_updates_follow_each_other_and_both_sign() {
    let (secret, key) = vault(1, "alice", "ipfs");
    let host_secret = [3u8; 32];
    let host_key = played::host_public(&host_secret).unwrap();
    let cid = cid_bytes(CODEC_RAW, &[7u8; 32]);
    let check = |u: &RootOrder, last: Option<&Root>| {
        check_root(u, last, "hosta", "a.example", "alice", "ipfs", &CHAIN, &key)
    };

    let first = signed_root(root(1, [0; 32], &cid), &secret);
    assert_eq!(check(&first, None), Ok(()));
    assert!(check(&signed_root(root(2, [0; 32], &cid), &secret), None)
        .unwrap_err()
        .contains("not the next"));
    assert!(check(&signed_root(root(1, [1; 32], &cid), &secret), None)
        .unwrap_err()
        .contains("does not follow"));
    assert!(
        check(&signed_root(root(1, [0; 32], &[1, 2, 3]), &secret), None)
            .unwrap_err()
            .contains("not a content id")
    );
    assert_eq!(
        check(&signed_root(root(1, [0; 32], &[]), &secret), None),
        Ok(()),
        "an empty root: no files"
    );

    let second = signed_root(root(2, root_digest(&first.root), &cid), &secret);
    assert_eq!(check(&second, Some(&first.root)), Ok(()));
    // The same update again, or one that skips: refused (a replay changes nothing).
    assert!(check(&first, Some(&first.root))
        .unwrap_err()
        .contains("not the next"));
    assert!(check(&second, Some(&second.root))
        .unwrap_err()
        .contains("not the next"));

    // Another host, another account's session, another signer.
    assert!(check_root(
        &first,
        None,
        "hostb",
        "b.example",
        "alice",
        "ipfs",
        &CHAIN,
        &key
    )
    .unwrap_err()
    .contains("another host"));
    assert!(check_root(
        &first,
        None,
        "hosta",
        "a.example",
        "bob",
        "ipfs",
        &CHAIN,
        &key
    )
    .unwrap_err()
    .contains("another account"));
    assert!(check_root(
        &first,
        None,
        "hosta",
        "a.example",
        "alice",
        "ipfs",
        &CHAIN,
        &vault(2, "alice", "ipfs").1
    )
    .unwrap_err()
    .contains("not signed"));

    // The host's answer.
    let ack = |u: &RootOrder, time: u64, bytes: u64| RootAck {
        root: u.root.clone(),
        signature: u.signature.clone(),
        host_time_ms: time,
        host_bytes: bytes,
        host_signature: played::host_sign(
            &host_secret,
            &ack_digest(&u.root, &u.signature, time, bytes),
        )
        .unwrap(),
    };
    let taken = ack(&first, NOW + 5, 12);
    assert_eq!(check_ack(&taken, &first, &host_key), Ok(()));
    assert!(check_ack(&taken, &second, &host_key)
        .unwrap_err()
        .contains("another update"));
    assert!(
        check_ack(&taken, &first, &played::host_public(&[4u8; 32]).unwrap())
            .unwrap_err()
            .contains("not by the key")
    );
    let mut forged = taken.clone();
    forged.host_bytes = 13;
    assert!(
        check_ack(&forged, &first, &host_key).is_err(),
        "what the host measured is under its signature"
    );

    // Read back: both signatures hold; a root of another account, or one the account never signed, does not pass.
    let stored = |a: &RootAck, account: &str| {
        check_stored_root(
            a,
            "hosta",
            "a.example",
            account,
            "ipfs",
            &CHAIN,
            &key,
            &host_key,
        )
    };
    assert_eq!(stored(&taken, "alice"), Ok(()));
    assert!(stored(&taken, "bob")
        .unwrap_err()
        .contains("another account"));
    let mut swapped = taken.clone();
    swapped.root.root = cid_bytes(CODEC_RAW, &[8u8; 32]);
    assert!(stored(&swapped, "alice")
        .unwrap_err()
        .contains("not signed by this account"));
}

#[test]
fn records_cross_as_they_were_packed() {
    let who = WhoAmI {
        version: VERSION,
        account: "hosta".into(),
        domains: vec!["a.example".into()],
        key: vec![2; 33],
        window_ms: live::WINDOW_MS,
        block: 7,
        block_ms: NOW,
        features: vec![feature::BLOCKS.into()],
    };
    assert_eq!(
        psio::from_pssz::<WhoAmI>(&psio::to_pssz(&who)).unwrap(),
        who
    );
    let stats = Stats {
        account: "alice".into(),
        bytes: 5,
        byte_ms: 1 << 70,
        ..Default::default()
    };
    assert_eq!(
        psio::from_pssz::<Stats>(&psio::to_pssz(&stats)).unwrap(),
        stats
    );
}

/// A host's nonce is checked by the host with no row: it says when it was
/// made, and only the host's key makes its tag.
#[test]
fn a_host_nonce_is_checked_with_one_hash_and_no_row() {
    let mac = |bytes: &[u8]| Some(hmac_sha256(&[7u8; 32], bytes));
    let nonce = host_nonce(mac, "a.example", NOW, [1, 2, 3, 4]).unwrap();
    assert!(host_nonce_live(mac, "a.example", &nonce, NOW));
    assert!(host_nonce_live(mac, "a.example", &nonce, NOW + NONCE_MS));
    // Too old; from the future; for another domain; another host's; changed anywhere; not 16 bytes.
    assert!(!host_nonce_live(
        mac,
        "a.example",
        &nonce,
        NOW + NONCE_MS + 1000
    ));
    assert!(!host_nonce_live(mac, "a.example", &nonce, NOW - 5000));
    assert!(!host_nonce_live(mac, "b.example", &nonce, NOW));
    assert!(!host_nonce_live(
        |bytes: &[u8]| Some(hmac_sha256(&[8u8; 32], bytes)),
        "a.example",
        &nonce,
        NOW
    ));
    for at in 0..16 {
        let mut other = nonce;
        other[at] ^= 1;
        assert!(!host_nonce_live(mac, "a.example", &other, NOW), "byte {at}");
    }
    assert!(!host_nonce_live(mac, "a.example", &nonce[..15], NOW));
    assert!(!host_nonce_live(mac, "a.example", &[0u8; 16], NOW));
    // Two challenges in the same second differ by their salt.
    assert_ne!(
        host_nonce(mac, "a.example", NOW, [1, 2, 3, 5]).unwrap(),
        nonce
    );
    // A LOCKED VAULT makes no nonce and takes none.
    let locked = |_: &[u8]| None;
    assert!(
        host_nonce(locked, "a.example", NOW, [1, 2, 3, 4]).is_none()
            && !host_nonce_live(locked, "a.example", &nonce, NOW)
    );
}

#[test]
fn months_begin_and_end_where_the_calendar_says() {
    const DAY: u64 = 86_400_000;
    assert_eq!(period_of(0), 197001);
    assert_eq!(period_end(197001), 31 * DAY);
    // 2026-12-12 and the turn of the year.
    let dec = 1_797_033_600_000u64; // 2026-12-12T00:00:00Z
    assert_eq!(period_of(dec), 202612);
    assert_eq!(period_of(period_end(202612) - 1), 202612);
    assert_eq!(period_of(period_end(202612)), 202701);
    // February in a leap year and in a common one.
    assert_eq!(period_end(202402) - period_end(202401), 29 * DAY);
    assert_eq!(period_end(202602) - period_end(202601), 28 * DAY);
    assert_eq!(
        period_end(210002) - period_end(210001),
        28 * DAY,
        "2100 is not a leap year"
    );
    for period in [202601, 202602, 202611, 202612, 202701] {
        assert_eq!(period_of(period_end(period) - 1), period);
        assert_ne!(period_of(period_end(period)), period);
    }
}

#[test]
fn what_is_stored_is_counted_in_each_month_for_the_time_it_was_there() {
    const DAY: u64 = 86_400_000;
    let nov20 = period_end(202610) + 19 * DAY;
    let mut meter = Meter {
        bytes: 1000,
        period: 202611,
        byte_ms: 5,
        at_ms: nov20,
    };
    let mut ended = Vec::new();
    // Nothing asked until the 3rd of February: November, December and January each end on the way.
    let feb3 = period_end(202701) + 2 * DAY;
    advance(&mut meter, feb3, |m| ended.push(m.clone()));
    assert_eq!(
        ended,
        vec![
            Meter {
                bytes: 1000,
                period: 202611,
                byte_ms: 5 + 1000 * (11 * DAY) as u128,
                at_ms: period_end(202611)
            },
            Meter {
                bytes: 1000,
                period: 202612,
                byte_ms: 1000 * (31 * DAY) as u128,
                at_ms: period_end(202612)
            },
            Meter {
                bytes: 1000,
                period: 202701,
                byte_ms: 1000 * (31 * DAY) as u128,
                at_ms: period_end(202701)
            },
        ]
    );
    assert_eq!(
        meter,
        Meter {
            bytes: 1000,
            period: 202702,
            byte_ms: 1000 * (2 * DAY) as u128,
            at_ms: feb3
        }
    );
    // Every millisecond is in exactly one month.
    let total: u128 = ended.iter().map(|m| m.byte_ms).sum::<u128>() + meter.byte_ms;
    assert_eq!(total, 5 + 1000 * (feb3 - nov20) as u128);
    // Within a month nothing ends; a clock that went back changes nothing.
    let before = meter.clone();
    advance(&mut meter, feb3 - DAY, |_| panic!("no month ended"));
    assert_eq!(meter, before);
    advance(&mut meter, feb3 + DAY, |_| panic!("no month ended"));
    assert_eq!(meter.byte_ms, before.byte_ms + 1000 * DAY as u128);
}

#[test]
fn a_statement_is_the_hosts_signed_word_and_its_charge_follows_from_its_numbers() {
    let host_secret = [3u8; 32];
    let host_key = played::host_public(&host_secret).unwrap();
    let mut s = Statement {
        host: "hosta".into(),
        domain: "a.example".into(),
        account: "alice".into(),
        app: "ipfs".into(),
        period: 202612,
        // 5 GB kept for thirty days, at 8,000 for a GB-month.
        byte_ms: 5 * GB * PRICE_MONTH_MS,
        storage_price: 8_000,
        // 1.5 GB in, 2 GB read, 0.25 GB read by the public, 0.25 GB by the relay, at 1,000 a GB.
        bytes_in: 1_500_000_000,
        bytes_out: 2_000_000_000,
        public_out: 250_000_000,
        relay_bytes: 250_000_000,
        net_price: 1_000,
        cpu_price: 77,
        requests: 1_000_000,
        ..Default::default()
    };
    assert_eq!(charge_of(&s), 5 * 8_000 + 4 * 1_000);
    s.charge = charge_of(&s);
    let sign = |s: &Statement| SignedStatement {
        statement: s.clone(),
        host_signature: played::host_sign(&host_secret, &statement_digest(s)).unwrap(),
    };
    let signed = sign(&s);
    let check = |signed: &SignedStatement| {
        check_statement(signed, "hosta", "a.example", "alice", "ipfs", &host_key)
    };
    assert_eq!(check(&signed), Ok(()));
    // About somebody else, by another key, or changed after signing.
    assert!(
        check_statement(&signed, "hosta", "a.example", "bob", "ipfs", &host_key)
            .unwrap_err()
            .contains("somebody else")
    );
    assert!(
        check_statement(&signed, "hostb", "a.example", "alice", "ipfs", &host_key)
            .unwrap_err()
            .contains("somebody else")
    );
    assert!(check_statement(
        &signed,
        "hosta",
        "a.example",
        "alice",
        "ipfs",
        &played::host_public(&[4u8; 32]).unwrap()
    )
    .unwrap_err()
    .contains("not signed"));
    let mut changed = signed.clone();
    changed.statement.bytes_out += 1_000_000_000;
    assert!(check(&changed).is_err());
    // A HOST THAT SIGNS A CHARGE ITS OWN NUMBERS DO NOT GIVE is caught by the client, signature and all.
    let mut over = s.clone();
    over.charge += 1;
    assert!(check(&sign(&over))
        .unwrap_err()
        .contains("not what the statement's own numbers give"));
    // Small use rounds down to nothing, never up.
    assert_eq!(
        charge_of(&Statement {
            byte_ms: GB * PRICE_MONTH_MS - 1,
            storage_price: 1,
            bytes_out: 999_999_999,
            net_price: 1,
            ..Default::default()
        }),
        0
    );
    // Numbers at the top of their range do not wrap.
    assert_eq!(
        charge_of(&Statement {
            byte_ms: u128::MAX,
            storage_price: u64::MAX,
            bytes_out: u64::MAX,
            net_price: u64::MAX,
            ..Default::default()
        }),
        u64::MAX
    );
}

#[test]
fn a_relay_credential_is_the_standard_shared_secret_one() {
    // RFC 2202, HMAC-SHA1 test case 2, as base64: the hash is the scheme's own.
    assert_eq!(
        ice_credential(b"Jefe", "what do ya want for nothing?"),
        "7/zfauXrL6LSdBbV8YTfnCWafHk="
    );
    let name = ice_username(1_797_033_600_999, "alice", "chat");
    assert_eq!(name, "1797033600:alice.chat");
    assert_eq!(
        ice_user(&name),
        Some(("alice".to_string(), "chat".to_string()))
    );
    for not in [
        "alice.chat",
        "x:alice.chat",
        "1797033600:alice",
        "1797033600:Alice.chat",
        "1797033600:alice.chat.more",
        "",
    ] {
        assert_eq!(ice_user(not), None, "{not}");
    }
    assert_ne!(
        ice_credential(b"one secret of the relay", &name),
        ice_credential(b"another secret of it", &name)
    );
    assert_ne!(
        ice_credential(b"one secret of the relay", &name),
        ice_credential(
            b"one secret of the relay",
            &ice_username(1_797_033_601_000, "alice", "chat")
        )
    );
}

#[test]
fn a_range_is_the_bytes_asked_for_or_none() {
    assert_eq!(range_of(None, 100), Ok(None));
    assert_eq!(range_of(Some("bytes=0-"), 100), Ok(Some((0, 100))));
    assert_eq!(range_of(Some("bytes=10-19"), 100), Ok(Some((10, 10))));
    assert_eq!(range_of(Some("bytes=90-1000"), 100), Ok(Some((90, 10))));
    assert_eq!(range_of(Some("bytes=-30"), 100), Ok(Some((70, 30))));
    assert_eq!(range_of(Some("bytes=-300"), 100), Ok(Some((0, 100))));
    // Bytes that are not there.
    assert_eq!(range_of(Some("bytes=100-"), 100), Err(()));
    assert_eq!(range_of(Some("bytes=-0"), 100), Err(()));
    assert_eq!(range_of(Some("bytes=0-"), 0), Err(()));
    // What this host does not act on is answered whole, as the standard lets it.
    for whole in [
        "bytes=0-1,5-6",
        "items=0-1",
        "bytes=5-2",
        "bytes=a-b",
        "bytes=",
        "bytes=-",
        "bytes=99999999999999999999-",
    ] {
        assert_eq!(range_of(Some(whole), 100), Ok(None), "{whole}");
    }
}

#[test]
fn a_files_blocks_are_read_from_its_top_block() {
    // A dag-pb node as the profile writes one: for each block a link
    // (field 2) of the id (1), an empty name (2) and a size (3); then the
    // file's own data (field 1).
    let leaf = |n: u8| cid_bytes(CODEC_RAW, &[n; 32]);
    let link = |cid: &[u8], size: u8| {
        let mut body = vec![0x0a, cid.len() as u8];
        body.extend_from_slice(cid);
        body.extend_from_slice(&[0x12, 0x00, 0x18, size]);
        let mut out = vec![0x12, body.len() as u8];
        out.extend(body);
        out
    };
    let mut node = Vec::new();
    for n in 1..=3 {
        node.extend(link(&leaf(n), 100));
    }
    node.extend_from_slice(&[0x0a, 0x04, 0x08, 0x02, 0x18, 0x07]);
    assert_eq!(file_links(&node), Some(vec![leaf(1), leaf(2), leaf(3)]));
    // Not such a node: cut short, a link that is no content id, no links, other bytes.
    assert_eq!(file_links(&node[..node.len() - 3]), None);
    assert_eq!(file_links(&link(&[1, 2, 3], 1)), None);
    assert_eq!(file_links(&[0x0a, 0x02, 0x08, 0x02]), None);
    assert_eq!(file_links(&[0xff; 40]), None);
    assert_eq!(file_links(&[]), None);
    // The types a public file is served as: never a page or a script.
    assert_eq!(public_type(Some("video/mp4")), "video/mp4");
    for never in [
        "text/html",
        "image/svg+xml",
        "application/javascript",
        "text/css",
        "application/xhtml+xml",
        "VIDEO/MP4",
        "",
    ] {
        assert_eq!(
            public_type(Some(never)),
            "application/octet-stream",
            "{never}"
        );
    }
    assert_eq!(public_type(None), "application/octet-stream");
}

/// EVERY ORDER of the steps of one removal (the last pin of a block is
/// dropped) and two stores of the same bytes by others: whoever is told
/// "stored" has the file, then and at the end.
#[test]
fn no_pin_is_left_without_its_file() {
    use keep::*;
    #[derive(Clone, Default)]
    struct World {
        row: Option<Kept>,
        file: bool,
        /// The removal: its next step, and when it marked.
        drop_at: u8,
        /// Each store: its next step, whether it holds a pin, whether it was told "stored".
        stores: [(u8, bool, bool); 2],
    }
    const MARK: u64 = 5;
    fn step(w: &mut World, who: usize) -> bool {
        if who == 2 {
            match w.drop_at {
                0 => {
                    let (row, last) = unpin(w.row.unwrap());
                    w.row = Some(row);
                    w.drop_at = if last { 1 } else { 9 };
                }
                1 => match begin(w.row, MARK) {
                    Some(row) => {
                        w.row = Some(row);
                        w.drop_at = 2;
                    }
                    None => w.drop_at = 9,
                },
                2 => {
                    w.file = false;
                    w.drop_at = 3;
                }
                3 => {
                    if end(w.row, MARK) {
                        w.row = None;
                    }
                    w.drop_at = 9;
                }
                _ => return false,
            }
            return true;
        }
        let me = &mut w.stores[who];
        match me.0 {
            0 => {
                w.file = true;
                me.0 = 1;
            }
            1 => match pin(w.row) {
                Some(row) => {
                    w.row = Some(row);
                    me.1 = true;
                    me.0 = 2;
                }
                // Told to wait: it asks again from the start.
                None => me.0 = 0,
            },
            2 => {
                w.file = true;
                me.2 = true;
                me.0 = 9;
            }
            _ => return false,
        }
        true
    }
    fn run(w: World, depth: u32, ends: &mut u32) {
        // Whoever was told "stored" has the file, at every moment after.
        assert!(
            !w.stores.iter().any(|s| s.2) || w.file,
            "told stored, and the file is gone"
        );
        let mut moved = false;
        // (A store told to wait asks again: bounded here, as a client's patience is.)
        if depth < 18 {
            for who in 0..3 {
                let mut next = w.clone();
                if step(&mut next, who) {
                    moved = true;
                    run(next, depth + 1, ends);
                }
            }
        }
        if !moved && depth < 18 {
            *ends += 1;
            let pins = w.stores.iter().filter(|s| s.1).count() as u32;
            assert_eq!(
                w.row.map_or(0, |r| r.pins),
                pins,
                "the row counts the pins that are held"
            );
            assert!(pins == 0 || w.file, "a pin without its file");
            assert!(
                w.row.is_none_or(|r| r.removing_ms == 0),
                "a removal that ended left its mark"
            );
            assert!(w.stores.iter().all(|s| s.2), "both stores end stored");
        }
    }
    let mut ends = 0;
    run(
        World {
            row: Some(Kept {
                pins: 1,
                removing_ms: 0,
            }),
            file: true,
            ..Default::default()
        },
        0,
        &mut ends,
    );
    assert!(ends > 1000, "{ends} orders");

    // WITHOUT THE MARK the same orders lose a file: the rule is what holds it. (A store that does not look again
    // after its pin, against a removal that does not mark.)
    let mut w = World {
        row: Some(Kept {
            pins: 1,
            removing_ms: 0,
        }),
        file: true,
        ..Default::default()
    };
    w.row = Some(unpin(w.row.unwrap()).0); // the last pin goes
    w.file = true; // a store sees the file there
    w.row = None; // the unmarked removal erases the row...
    w.row = pin(w.row); // ...the store pins...
    w.file = false; // ...and the removal takes the file.
    assert!(w.row.unwrap().pins == 1 && !w.file);

    // A removal that never ended is ended by ONE of those who find it, and only after it is old.
    let stuck = Some(Kept {
        pins: 0,
        removing_ms: 100,
    });
    assert_eq!(pin(stuck), None);
    let first = take_over(stuck, 100, 40_000);
    assert_eq!(
        first,
        Some(Kept {
            pins: 0,
            removing_ms: 40_000
        })
    );
    assert_eq!(
        take_over(first, 100, 40_001),
        None,
        "the second finds it taken"
    );
    assert!(end(first, 40_000) && !end(first, 100));
    assert_eq!(
        begin(
            Some(Kept {
                pins: 2,
                removing_ms: 0
            }),
            7
        ),
        None,
        "a block somebody pins is not removed"
    );
    assert_eq!(begin(stuck, 7), None, "nor one already being removed");
}

#[test]
fn the_live_set_value_and_the_two_lists_of_a_root_update() {
    use crate::live::{
        delta, delta_digest, lists, set_of, toggle, window_ok, MIN_WINDOW_MS, ORDER_IDS,
    };
    let id = |n: u16| crate::cid_bytes(0x55, &sha256(&n.to_le_bytes()));
    // THE SET VALUE does not depend on the order, and a block joining and leaving is the same step.
    let (a, b, c) = (id(1), id(2), id(3));
    assert_eq!(set_of([&a, &b, &c]), set_of([&c, &a, &b]));
    assert_eq!(set_of(Vec::<&Vec<u8>>::new()), Some([0u8; 32]));
    assert_ne!(set_of([&a, &b]), set_of([&a, &c]));
    let mut set = set_of([&a, &b]).unwrap();
    toggle(&mut set, &crate::live::mark(&c).unwrap());
    assert_eq!(Some(set), set_of([&a, &b, &c]));
    toggle(&mut set, &crate::live::mark(&a).unwrap());
    assert_eq!(Some(set), set_of([&b, &c]));
    // A block is its digest: the codec of the id is not part of it. What is not a content id has no value.
    assert_eq!(
        crate::live::mark(&crate::cid_bytes(0x70, &[9; 32])),
        crate::live::mark(&crate::cid_bytes(0x55, &[9; 32]))
    );
    assert_eq!(set_of([&vec![1u8, 2, 3]]), None);
    // THE TWO LISTS: what the new root names and the old did not, and the reverse; each id once, sorted.
    let (adopt, release) = delta(
        &[a.clone(), b.clone(), b.clone()],
        &[c.clone(), b.clone(), c.clone()],
    );
    assert_eq!(
        (adopt.clone(), release.clone()),
        (vec![c.clone()], vec![a.clone()])
    );
    assert_eq!(delta(&[a.clone()], &[a.clone()]), (vec![], vec![]));
    // Applying them to the old set's value gives the new set's.
    let mut value = set_of([&a, &b]).unwrap();
    for cid in adopt.iter().chain(&release) {
        toggle(&mut value, &crate::live::mark(cid).unwrap());
    }
    assert_eq!(Some(value), set_of([&b, &c]));
    // The digest the root signs tells the lists apart, and which list an id is in.
    assert_ne!(
        delta_digest(&adopt, &release, &[]),
        delta_digest(&release, &adopt, &[])
    );
    assert_ne!(
        delta_digest(&[a.clone(), b.clone()], &[], &[]),
        delta_digest(&[a.clone()], &[b.clone()], &[])
    );
    // AN ORDER'S LISTS: the root signs them; an id twice, in one list or in both, is refused; so is one id over the bound.
    let order = |adopt: Vec<Vec<u8>>, release: Vec<Vec<u8>>| {
        let mut r = root(2, [0; 32], &a);
        r.delta = delta_digest(&adopt, &release, &[]).to_vec();
        RootOrder {
            root: r,
            adopt,
            release,
            share: Vec::new(),
            signature: Vec::new(),
        }
    };
    assert_eq!(
        lists(&order(vec![a.clone()], vec![b.clone()]))
            .unwrap()
            .0
            .len(),
        1
    );
    assert_eq!(
        lists(&order(vec![a.clone(), a.clone()], vec![]))
            .unwrap_err()
            .0,
        400
    );
    assert_eq!(
        lists(&order(vec![a.clone()], vec![a.clone()]))
            .unwrap_err()
            .0,
        400
    );
    assert_eq!(lists(&order(vec![vec![7; 5]], vec![])).unwrap_err().0, 400);
    let mut changed = order(vec![a.clone()], vec![b.clone()]);
    changed.release = vec![c.clone()];
    assert_eq!(lists(&changed).unwrap_err().0, 400);
    let many: Vec<Vec<u8>> = (0..ORDER_IDS as u16 + 1).map(id).collect();
    assert!(lists(&order(many[..ORDER_IDS].to_vec(), vec![])).is_ok());
    assert!(lists(&order(
        many[..ORDER_IDS - 1].to_vec(),
        vec![many[ORDER_IDS].clone()]
    ))
    .is_ok());
    assert_eq!(
        lists(&order(many.clone(), vec![])).unwrap_err(),
        (413, state::TOO_MANY)
    );
    assert_eq!(
        lists(&order(
            many[..ORDER_IDS].to_vec(),
            vec![many[ORDER_IDS].clone()]
        ))
        .unwrap_err(),
        (413, state::TOO_MANY)
    );
    // THE WINDOW: never under an hour, but at a host built for tests.
    assert!(window_ok(MIN_WINDOW_MS, false) && !window_ok(MIN_WINDOW_MS - 1, false));
    assert!(window_ok(2_000, true) && !window_ok(0, true));
}

/// WHO MAY READ WHAT AN ORDER ADOPTS (S1): a level is for a block the order
/// adopts, each block once; a file's level is the level of every block it
/// names; a block of two files has the more open.
#[test]
fn a_root_order_says_who_may_read_what_it_adopts() {
    use live::{ids_of, levels, only, shares, shares_for};
    let id = |n: u8| cid_bytes(CODEC_RAW, &[n; 32]);
    let order = |adopt: Vec<Vec<u8>>, share: Vec<Share>| RootOrder {
        adopt,
        share,
        ..Default::default()
    };
    let share = |read: u8, readers: &[&str], cids: Vec<Vec<u8>>| Share {
        read,
        readers: readers.iter().map(|r| r.to_string()).collect(),
        cids,
    };
    let adopt = vec![id(1), id(2), id(3)];
    assert_eq!(shares(&order(adopt.clone(), vec![])), Ok(vec![None; 3]));
    assert_eq!(
        shares(&order(
            adopt.clone(),
            vec![
                share(read::LIST, &["bob"], vec![id(3)]),
                share(read::PUBLIC, &[], vec![id(1)])
            ]
        )),
        Ok(vec![Some(1), None, Some(0)])
    );
    for bad in [
        vec![share(read::PUBLIC, &[], vec![id(9)])],
        vec![share(read::PUBLIC, &[], vec![id(1), id(1)])],
        vec![
            share(read::PUBLIC, &[], vec![id(1)]),
            share(read::SIGNED_IN, &[], vec![id(1)]),
        ],
        vec![share(read::LIST, &[], vec![id(1)])],
        vec![share(read::SIGNED_IN, &["bob"], vec![id(1)])],
        vec![share(0, &[], vec![id(1)])],
        vec![share(4, &[], vec![id(1)])],
        vec![share(read::PUBLIC, &[], vec![])],
        vec![share(read::PUBLIC, &[], vec![vec![1, 2, 3]])],
        vec![share(read::PUBLIC, &[], vec![id(1)]); live::ORDER_SHARES + 1],
    ] {
        assert_eq!(
            shares(&order(adopt.clone(), bad.clone())),
            Err(()),
            "{bad:?}"
        );
    }
    // The account signs the levels with the lists.
    assert_ne!(
        live::delta_digest(&adopt, &[], &[]),
        live::delta_digest(&adopt, &[], &[share(read::PUBLIC, &[], vec![id(1)])])
    );

    // A FILE'S LEVEL IS EVERY BLOCK'S: a sealed file's parts; an unsealed file's parts and its own id's block.
    let file =
        |path: &str, top: u8, parts: &[u8], sealed: bool, level: u8, readers: &[&str]| TreeFile {
            path: path.into(),
            size: 1,
            cid: cid_text(&id(top)),
            sealed_key: if sealed { vec![7; 80] } else { vec![] },
            parts: parts.iter().map(|n| id(*n)).collect(),
            time_ms: 0,
            read: level,
            readers: readers.iter().map(|r| r.to_string()).collect(),
        };
    let sealed = file("a", 10, &[11, 12], true, read::LIST, &["bob"]);
    let plain = file("b", 20, &[21, 22], false, read::SIGNED_IN, &[]);
    let own = file("c", 30, &[31], false, 0, &[]);
    assert_eq!(ids_of(&sealed), vec![id(11), id(12)]);
    assert_eq!(ids_of(&plain), vec![id(21), id(22), id(20)]);
    let files = [sealed.clone(), plain.clone(), own.clone()];
    let all: Vec<Vec<u8>> = files.iter().flat_map(ids_of).collect();
    assert_eq!(
        shares_for(&files, &all),
        Ok(vec![
            share(read::LIST, &["bob"], vec![id(11), id(12)]),
            share(read::SIGNED_IN, &[], vec![id(21), id(22), id(20)]),
        ])
    );
    // Only what an order adopts is said in it.
    assert_eq!(
        only(
            &shares_for(&files, &all).unwrap(),
            &[id(12), id(31), id(20)]
        ),
        vec![
            share(read::LIST, &["bob"], vec![id(12)]),
            share(read::SIGNED_IN, &[], vec![id(20)]),
        ]
    );
    // THE SAME BYTES AT TWO PATHS: the more open level; of two lists, the accounts of both.
    let twice = [
        file("a", 10, &[11], true, read::LIST, &["bob"]),
        file("b", 10, &[11], true, read::LIST, &["carol", "bob"]),
        file("c", 40, &[41], true, 0, &[]),
        file("d", 40, &[41], true, read::PUBLIC, &[]),
        file("e", 40, &[41], true, read::LIST, &["bob"]),
    ];
    let of = levels(&twice);
    assert_eq!(
        of[&[11; 32]],
        (
            id(11),
            read::LIST,
            vec!["bob".to_string(), "carol".to_string()]
        )
    );
    assert_eq!(of[&[41; 32]], (id(41), read::PUBLIC, vec![]));
    // The list refuses a level that is none.
    let tree = |f: TreeFile| Tree {
        version: VERSION,
        files: vec![f],
        folders: vec![],
    };
    assert!(tree_fault(&tree(sealed)).is_none() && tree_fault(&tree(own)).is_none());
    assert!(tree_fault(&tree(file("a", 1, &[2], true, read::LIST, &[]))).is_some());
    assert!(tree_fault(&tree(file("a", 1, &[2], true, read::PUBLIC, &["bob"]))).is_some());
    assert!(tree_fault(&tree(file("a", 1, &[2], true, 7, &[]))).is_some());
}

#[test]
fn a_swarm_pass_admits_only_as_the_host_signed_it_and_only_for_seconds() {
    let secret = [0x5a; 32];
    let key = played::host_public(&secret).unwrap().to_vec();
    let other = played::host_public(&[0x5b; 32]).unwrap().to_vec();
    let now = 1_000_000u64;
    let chain = [0xc1u8; 32];
    let pass = SwarmPass {
        chain: chain.to_vec(),
        host: "hosta".into(),
        id: vec![7; 16],
        manifest: cid_bytes(CODEC_RAW, &sha256(b"manifest")),
        account: "alice".into(),
        charged: "alice".into(),
        expires_ms: now + SWARM_PASS_MS,
    };
    let text_of = |pass: &SwarmPass, secret: &[u8; 32]| {
        swarm_pass_text(&SignedSwarmPass {
            pass: pass.clone(),
            signature: played::host_sign(secret, &swarm_pass_digest(pass)).unwrap(),
        })
    };
    let registry = |host: &str| (host == "hosta").then(|| key.clone());
    let text = text_of(&pass, &secret);
    assert!(text.len() <= SWARM_PASS_TEXT);
    assert_eq!(swarm_pass_open(&text, now, &chain, registry), Ok(pass.clone()));
    // THE TWO CLOCKS MAY DIFFER BY THE TOLERANCE, EACH WAY, and the pass admits: a tracker behind the host
    // sees a pass good for longer than a pass is; one ahead sees it past its end.
    let (life, skew) = (SWARM_PASS_MS, SWARM_PASS_SKEW_MS);
    for at in [now - 1, now - skew, now + life, now + life + skew - 1] {
        assert_eq!(swarm_pass_open(&text, at, &chain, registry), Ok(pass.clone()), "{at}");
    }
    // Past the tolerance, either way (signed by the host all the same): ended; good for too long.
    assert_eq!(swarm_pass_open(&text, now + life + skew, &chain, registry), Err("the pass has ended"));
    assert_eq!(swarm_pass_open(&text, now - skew - 1, &chain, registry), Err("not a pass"));
    // IN SECONDS, not in the constants' own terms (a tolerance of the session check's five minutes would
    // pass every line above): 31 s past its end it is ended; a pass good for 61 s more is none.
    assert_eq!(swarm_pass_open(&text, pass.expires_ms + 31_000, &chain, registry), Err("the pass has ended"));
    assert_eq!(swarm_pass_open(&text, pass.expires_ms - 61_000, &chain, registry), Err("not a pass"));
    // A used id is remembered until no clock within the tolerance admits the pass.
    assert_eq!(swarm_pass_forget_ms(&pass), now + life + skew);
    assert!(swarm_pass_open(&text, swarm_pass_forget_ms(&pass) - 1, &chain, registry).is_ok());
    assert!(swarm_pass_open(&text, swarm_pass_forget_ms(&pass), &chain, registry).is_err());

    // THE NETWORK: the same pass at the tracker of another chain admits nobody; nor does one that names
    // no chain, or half of one.
    assert_eq!(swarm_pass_open(&text, now, &[0xc2; 32], registry), Err("a pass for another network"));
    for other in [Vec::new(), chain[..16].to_vec()] {
        let named = SwarmPass { chain: other, ..pass.clone() };
        assert_eq!(swarm_pass_open(&text_of(&named, &secret), now, &chain, registry), Err("a pass for another network"));
    }

    // Another key's signature; the registry's key is another; the host is no host.
    assert_eq!(swarm_pass_open(&text_of(&pass, &[0x5b; 32]), now, &chain, registry), Err("not a host's pass"));
    assert_eq!(swarm_pass_open(&text, now, &chain, |_| Some(other.clone())), Err("not a host's pass"));
    assert_eq!(swarm_pass_open(&text, now, &chain, |_| None), Err("not a host's pass"));
    let elsewhere = SwarmPass { host: "hostb".into(), ..pass.clone() };
    assert_eq!(swarm_pass_open(&text_of(&elsewhere, &secret), now, &chain, registry), Err("not a host's pass"));

    // EVERY member is under the signature: the true signature with any one member changed admits nobody.
    let signature = played::host_sign(&secret, &swarm_pass_digest(&pass)).unwrap();
    let changes: Vec<Box<dyn Fn(&mut SwarmPass)>> = vec![
        Box::new(|p| p.id[0] ^= 1),
        Box::new(|p| p.manifest = cid_bytes(CODEC_RAW, &sha256(b"another video"))),
        Box::new(|p| p.account = "bob".into()),
        Box::new(|p| p.charged = "bob".into()),
        Box::new(|p| p.expires_ms -= 1),
    ];
    for change in changes {
        let mut changed = pass.clone();
        change(&mut changed);
        let forged = swarm_pass_text(&SignedSwarmPass { pass: changed, signature: signature.clone() });
        assert_eq!(swarm_pass_open(&forged, now, &chain, registry), Err("not a host's pass"));
    }
    // (The network is under it too: this pass with another chain's id written in, at that chain's tracker.)
    let moved = swarm_pass_text(&SignedSwarmPass { pass: SwarmPass { chain: vec![0xc2; 32], ..pass.clone() }, signature: signature.clone() });
    assert_eq!(swarm_pass_open(&moved, now, &[0xc2; 32], registry), Err("not a host's pass"));
    // A statement of another kind signed by the same key is no pass (the tag): the digest without the tag.
    let untagged = SignedSwarmPass { pass: pass.clone(), signature: played::host_sign(&secret, &sha256(&psio::to_pssz(&pass))).unwrap() };
    assert_eq!(swarm_pass_open(&swarm_pass_text(&untagged), now, &chain, registry), Err("not a host's pass"));

    // What is not a pass at all, signed or not.
    let file = SwarmPass { manifest: cid_bytes(CODEC_DAG_PB, &sha256(b"manifest")), ..pass.clone() };
    let short = SwarmPass { id: vec![7; 8], ..pass.clone() };
    let nobody = SwarmPass { account: String::new(), ..pass.clone() };
    for bad in [file, short, nobody] {
        assert_eq!(swarm_pass_open(&text_of(&bad, &secret), now, &chain, registry), Err("not a pass"));
    }
    for junk in ["", "zz", "00", &text[..text.len() - 2], &format!("{text}00"), &"0".repeat(SWARM_PASS_TEXT + 2)] {
        assert!(swarm_pass_open(junk, now, &chain, registry).is_err(), "{junk:?}");
    }
}

/// THE FAULTS THIS CATCHES: passes without bound in a minute; a minute
/// that never ends (an account shut out for good after its first twelve);
/// a refused ask counted, so that asking keeps an account shut out.
#[test]
fn swarm_passes_are_bounded_a_minute_and_the_minute_ends() {
    let start = 5_000_000u64;
    let mut kept = None;
    for n in 1..=SWARM_PASSES_PER_MINUTE {
        let (row, given) = swarm_pass_count(kept, start + n as u64);
        assert!(given, "{n}");
        assert_eq!(row, (start + 1, n));
        kept = Some(row);
    }
    // Full: none given, and asking again changes nothing that is kept.
    for later in [100, 30_000, 60_000] {
        assert_eq!(swarm_pass_count(kept, start + later), ((start + 1, SWARM_PASSES_PER_MINUTE), false), "{later}");
    }
    // The minute ended: the next one begins with this pass.
    assert_eq!(swarm_pass_count(kept, start + 60_001), ((start + 60_001, 1), true));
    // (A clock that went back does not open a new minute.)
    assert_eq!(swarm_pass_count(kept, start - 10), ((start + 1, SWARM_PASSES_PER_MINUTE), false));
}

/// THE FAULTS THIS CATCHES: a new file taking the level of a folder it
/// is not in (one whose name only begins the same, or the folder OUTSIDE
/// a nearer one that is shared otherwise), and a list taken that names a
/// folder shared with a level that is none.
#[test]
fn a_new_file_is_in_the_nearest_shared_folder_above_it() {
    let folder = |path: &str, read: u8, readers: &[&str]| TreeFolder {
        path: path.to_string(),
        read,
        readers: readers.iter().map(|r| r.to_string()).collect(),
    };
    let folders = vec![
        folder("docs", read::SIGNED_IN, &[]),
        folder("docs/deep", read::LIST, &["bob"]),
    ];
    let of = |path: &str| folder_of(&folders, path).map(|f| f.path.as_str());
    assert_eq!(of("docs/a.txt"), Some("docs"));
    assert_eq!(of("docs/deep/b.txt"), Some("docs/deep"));
    assert_eq!(of("docs/deep/er/c.txt"), Some("docs/deep"));
    assert_eq!(of("docs/deeper/c.txt"), Some("docs"));
    // A file is in no folder of its own name, nor in one whose name only begins the same.
    for path in ["docs", "docs-other/x.txt", "doc/x.txt", "x/docs/a.txt"] {
        assert_eq!(of(path), None, "{path}");
    }
    assert_eq!(of("docs/deep"), Some("docs"));

    let tree = |folders: Vec<TreeFolder>| Tree {
        version: VERSION,
        files: vec![],
        folders,
    };
    assert!(tree_fault(&tree(folders.clone())).is_none());
    // It crosses sealed as it is.
    let packed = psio::to_pssz(&tree(folders.clone()));
    assert_eq!(psio::from_pssz::<Tree>(&packed).unwrap().folders, folders);
    for bad in [
        vec![folder("docs", 0, &[])],
        vec![folder("docs", 7, &[])],
        vec![folder("docs", read::LIST, &[])],
        vec![folder("docs", read::PUBLIC, &["bob"])],
        vec![folder("docs/", read::PUBLIC, &[])],
        vec![folder("../docs", read::PUBLIC, &[])],
        vec![
            folder("b", read::PUBLIC, &[]),
            folder("a", read::PUBLIC, &[]),
        ],
        vec![
            folder("a", read::PUBLIC, &[]),
            folder("a", read::SIGNED_IN, &[]),
        ],
    ] {
        assert!(tree_fault(&tree(bad.clone())).is_some(), "{bad:?}");
    }
}

/// WHO PAYS for a read by somebody other than the owner, every case. Planted and caught here: the level alone
/// deciding (a signed-in reader of a public file charged to the owner); a public read with no session charged
/// to a reader who is not there.
#[test]
fn a_signed_in_reader_pays_at_every_level_and_the_owner_only_for_a_public_read_with_no_session() {
    use read::{pays, Pays, LIST, PUBLIC, SIGNED_IN};
    for level in [PUBLIC, SIGNED_IN, LIST] {
        assert_eq!(pays(level, true), Some(Pays::Reader), "level {level}");
    }
    assert_eq!(pays(PUBLIC, false), Some(Pays::Owner));
    assert_eq!((pays(SIGNED_IN, false), pays(LIST, false)), (None, None));
}

// ---- the node's vault, as the host asks it ---------------------------------

/// A VAULT THAT IS PLAYED, keeping what `rust/node/psinode/VAULT.md` section 7 says a node-local service is
/// answered: `unlocked`, `spki`, `sign`, `epoch` (which make the key at first use), `mac`, `secret`; any other
/// method refused whatever the state; "the node has no vault yet" and "the node's vault is locked" as the
/// reply's error; an epoch that is neither the one that signs nor a prepared next one refused by name.
struct PlayedVault {
    /// 0: the node has none. 1: locked. 2: unlocked.
    state: u8,
    epoch: u32,
    prepared: bool,
    secrets: std::collections::BTreeMap<String, Vec<u8>>,
    /// The methods asked, in order.
    asked: Vec<String>,
    /// An admin activates the prepared key when this many requests have been answered.
    activate_after: Option<usize>,
}
impl PlayedVault {
    fn unlocked() -> PlayedVault {
        PlayedVault {
            state: 2,
            epoch: 0,
            prepared: false,
            secrets: Default::default(),
            asked: Vec::new(),
            activate_after: None,
        }
    }
    fn secret_of(label: &str, epoch: u32) -> [u8; 32] {
        sha256_of(&[b"played vault", label.as_bytes(), &epoch.to_le_bytes()])
    }
    fn key(label: &str, epoch: u32) -> [u8; 33] {
        played::host_public(&Self::secret_of(label, epoch)).unwrap()
    }
    fn spki(label: &str, epoch: u32) -> Vec<u8> {
        let key = p256::ecdsa::SigningKey::from_slice(&Self::secret_of(label, epoch)).unwrap();
        let mut der = hex_bytes("3059301306072a8648ce3d020106082a8648ce3d030107034200");
        der.extend_from_slice(key.verifying_key().to_encoded_point(false).as_bytes());
        der
    }
    fn epoch_for(&self, name: &str, text: &str) -> Result<u32, String> {
        if text.is_empty() {
            return Ok(self.epoch);
        }
        let asked: u32 = text.parse().map_err(|_| "not an epoch".to_string())?;
        if asked == self.epoch || (self.prepared && asked == self.epoch + 1) {
            Ok(asked)
        } else {
            Err(format!("x-files.{name} has no epoch {asked}"))
        }
    }
    fn step(&mut self, r: &vault::Request) -> Result<vault::Reply, String> {
        let reply = vault::Reply::default();
        if !["unlocked", "spki", "sign", "mac", "secret", "epoch"].contains(&r.method.as_str()) {
            return Err(format!(
                "{} is not a method a service may ask of the vault",
                r.method
            ));
        }
        if r.method == "unlocked" {
            return Ok(vault::Reply {
                flag: self.state == 2,
                ..reply
            });
        }
        match self.state {
            0 => return Err("the node has no vault yet".to_string()),
            1 => return Err("the node's vault is locked".to_string()),
            _ => {}
        }
        Ok(match r.method.as_str() {
            "spki" => vault::Reply {
                bytes: Self::spki(&r.name, self.epoch_for(&r.name, &r.text)?),
                ..reply
            },
            "sign" => {
                let epoch = self.epoch_for(&r.name, &r.text)?;
                let digest: [u8; 32] = r
                    .bytes
                    .clone()
                    .try_into()
                    .map_err(|_| "a digest is 32 bytes".to_string())?;
                vault::Reply {
                    bytes: played::host_sign(&Self::secret_of(&r.name, epoch), &digest).unwrap(),
                    ..reply
                }
            }
            "mac" => vault::Reply {
                bytes: hmac_sha256(&Self::secret_of(&r.name, u32::MAX), &r.bytes).to_vec(),
                ..reply
            },
            "secret" => vault::Reply {
                flag: self.secrets.contains_key(&r.name),
                bytes: self.secrets.get(&r.name).cloned().unwrap_or_default(),
                ..reply
            },
            _ => vault::Reply {
                text: self.epoch.to_string(),
                flag: self.prepared,
                ..reply
            },
        })
    }
}
impl vault::Vault for PlayedVault {
    fn ask(&mut self, request: &vault::Request) -> vault::Reply {
        let reply = self.step(request).unwrap_or_else(|error| vault::Reply {
            error: Some(error),
            ..vault::Reply::default()
        });
        self.asked.push(request.method.clone());
        if self.activate_after == Some(self.asked.len()) && self.prepared {
            (self.epoch, self.prepared) = (self.epoch + 1, false);
        }
        reply
    }
}
fn sha256_of(parts: &[&[u8]]) -> [u8; 32] {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    for part in parts {
        hash.update(part);
    }
    hash.finalize().into()
}
fn hex_bytes(text: &str) -> Vec<u8> {
    from_hex(text).unwrap()
}

/// The request and the reply are the vault module's, byte for byte: the two byte strings both nodes fix
/// (`doc/consensus/host-api.md`, section 17). A field out of order, or one more or less, fails here.
#[test]
fn the_request_and_the_reply_are_packed_as_the_nodes_vault_packs_them() {
    assert_eq!(
        hex(&psio::to_pssz(&vault::Request {
            method: "spki".into(),
            name: "host".into(),
            ..Default::default()
        })),
        "1c0000001c00000020000000240000002400000024000000240000002400000073706b69686f7374"
    );
    let none: vault::Reply = psio::from_pssz(&hex_bytes(
        "11000000110000002b0000002b0000002b0000000001746865206e6f646520686173206e6f207661756c7420796574",
    ))
    .unwrap();
    assert_eq!(
        none,
        vault::Reply {
            error: Some("the node has no vault yet".into()),
            ..Default::default()
        }
    );
}

/// A public key as a node's vault gives it (this one read from head's Rust node, `GET /native/admin/keys`) is
/// the 33 bytes the chain holds; anything that is not exactly a P-256 key in that form is no key.
#[test]
fn a_public_key_of_the_vault_is_its_33_bytes_and_nothing_else_is_a_key() {
    let der = hex_bytes("3059301306072a8648ce3d020106082a8648ce3d0301070342000442a6706a1b36bfc838d15294c03008e5b43f7190bb6f4f11fe1b45b2397113757e844e21d5aacefd0c9de6849e8fcd62590c2f6e62a9f2dd06074edf4b249371");
    assert_eq!(
        vault::key_of_spki(&der).map(|key| hex(&key)).as_deref(),
        Some("0342a6706a1b36bfc838d15294c03008e5b43f7190bb6f4f11fe1b45b239711375")
    );
    // An even y: 02.
    let even = (0u32..)
        .map(|epoch| PlayedVault::spki("host", epoch))
        .find(|der| der[90] & 1 == 0)
        .unwrap();
    assert_eq!(vault::key_of_spki(&even).unwrap()[0], 2);
    // Not the curve named (secp256k1's object id in place of prime256v1's), cut short, one byte more, a point
    // that is not on the curve.
    let mut other_curve = der.clone();
    other_curve[22] ^= 1;
    let mut off_curve = der.clone();
    off_curve[90] ^= 1;
    let mut longer = der.clone();
    longer.push(0);
    for not_a_key in [
        &other_curve,
        &der[..90].to_vec(),
        &longer,
        &off_curve,
        &Vec::new(),
    ] {
        assert_eq!(vault::key_of_spki(not_a_key), None);
    }
}

/// A VAULT THAT IS LOCKED, OR NOT THERE, gives the host nothing and its own words: no key, no signature, no
/// tag, no secret. Planted and caught here: a locked vault taken for an unlocked one (`unlocked` answering
/// from the reply's being there; a reply's error not read).
#[test]
fn a_locked_or_absent_vault_gives_nothing_and_says_why() {
    for (state, words) in [
        (0, "the node has no vault yet"),
        (1, "the node's vault is locked"),
    ] {
        let mut played = PlayedVault {
            state,
            ..PlayedVault::unlocked()
        };
        assert!(!vault::unlocked(&mut played));
        assert_eq!(
            vault::signer(&mut played, vault::HOST),
            Err(words.to_string())
        );
        let shown = vault::Signer {
            epoch: 0,
            key: PlayedVault::key("host", 0),
            next: None,
        };
        assert_eq!(
            vault::sign(&mut played, vault::HOST, &shown, &[7; 32]),
            Err(words.to_string())
        );
        assert_eq!(
            vault::mac(&mut played, vault::NONCE, b"nonce"),
            Err(words.to_string())
        );
        assert_eq!(
            vault::secret(&mut played, vault::RELAY),
            Err(words.to_string())
        );
    }
    let mut open = PlayedVault::unlocked();
    assert!(vault::unlocked(&mut open));
    assert_eq!(vault::secret(&mut open, vault::RELAY), Ok(None));
    open.secrets
        .insert("relay".into(), b"the relay's secret".to_vec());
    assert_eq!(
        vault::secret(&mut open, vault::RELAY),
        Ok(Some(b"the relay's secret".to_vec()))
    );
    assert_eq!(
        vault::mac(&mut open, vault::NONCE, b"nonce"),
        Ok(hmac_sha256(
            &PlayedVault::secret_of("nonce", u32::MAX),
            b"nonce"
        ))
    );
}

/// THE KEY THE HOST SHOWS IS THE KEY IT SIGNS WITH, through a rotation. Planted and caught here: the epoch
/// ignored when signing (the vault then signs with whichever key is current, and after a rotation that is
/// not the key shown); the epoch ignored when the next key is read (the prepared key shown is the old one).
#[test]
fn what_is_signed_verifies_under_the_key_shown_or_nothing_is_signed() {
    let digest = [9u8; 32];
    let mut played = PlayedVault::unlocked();
    let signer = vault::signer(&mut played, vault::HOST).unwrap();
    assert_eq!(
        signer,
        vault::Signer {
            epoch: 0,
            key: PlayedVault::key("host", 0),
            next: None
        }
    );
    let signature = vault::sign(&mut played, vault::HOST, &signer, &digest).unwrap();
    assert!(host_verify(&signer.key, &digest, &signature));

    // AN ADMIN PREPARES THE NEXT KEY: it is shown, to be published; the old one still signs.
    played.prepared = true;
    let signer = vault::signer(&mut played, vault::HOST).unwrap();
    assert_eq!(
        (signer.epoch, signer.key, signer.next),
        (
            0,
            PlayedVault::key("host", 0),
            Some(PlayedVault::key("host", 1))
        )
    );
    assert_ne!(signer.next, Some(signer.key));
    let signature = vault::sign(&mut played, vault::HOST, &signer, &digest).unwrap();
    assert!(host_verify(&signer.key, &digest, &signature));

    // THE ADMIN ACTIVATES IT BETWEEN the host's reading the key and its signing: nothing is signed (the vault
    // has no such epoch any more), rather than a signature under a key other than the one shown.
    played.asked.clear();
    played.activate_after = Some(3);
    let shown = vault::signer(&mut played, vault::HOST).unwrap();
    assert_eq!(played.asked, ["epoch", "spki", "spki"]);
    assert_eq!((played.epoch, shown.epoch), (1, 0));
    match vault::sign(&mut played, vault::HOST, &shown, &digest) {
        Err(why) => assert_eq!(why, "x-files.host has no epoch 0"),
        Ok(signature) => panic!(
            "signed after the rotation; under the key shown: {}",
            host_verify(&shown.key, &digest, &signature)
        ),
    }
    // The next request reads the new key and signs with it.
    let signer = vault::signer(&mut played, vault::HOST).unwrap();
    assert_eq!(
        (signer.epoch, signer.key, signer.next),
        (1, PlayedVault::key("host", 1), None)
    );
    let signature = vault::sign(&mut played, vault::HOST, &signer, &digest).unwrap();
    assert!(host_verify(&signer.key, &digest, &signature));
    assert!(!host_verify(&shown.key, &digest, &signature));
}

/// A HOST IS PUBLISHED when the key on chain is the key that signs. Planted and caught here: a rotation not
/// published shown as published (the chain's key compared with either of the vault's two, or with the
/// prepared one).
#[test]
fn a_rotation_that_is_not_published_is_not_shown_as_published() {
    let (old, new) = (PlayedVault::key("host", 0), PlayedVault::key("host", 1));
    let before = vault::Signer {
        epoch: 0,
        key: old,
        next: None,
    };
    let prepared = vault::Signer {
        epoch: 0,
        key: old,
        next: Some(new),
    };
    let after = vault::Signer {
        epoch: 1,
        key: new,
        next: None,
    };
    for (on_chain, signer, want, what) in [
        (&old[..], &before, true, "the key on chain signs"),
        (&[][..], &before, false, "no key on chain"),
        (
            &old[..],
            &prepared,
            true,
            "prepared, the old key signs and is on chain",
        ),
        (
            &new[..],
            &prepared,
            false,
            "the next key published before it signs: nobody can verify this host now",
        ),
        (&old[..], &after, false, "ACTIVATED AND NOT PUBLISHED"),
        (&new[..], &after, true, "activated and published"),
    ] {
        assert_eq!(vault::published(on_chain, signer), want, "{what}");
    }
}

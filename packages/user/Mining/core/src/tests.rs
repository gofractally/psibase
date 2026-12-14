//! Native tests of the rules. The first is a published proof: Namecoin's
//! block 700000 (hash 77b3d224…11d4bd), the 80-byte header followed by
//! its auxiliary proof of work, whose parent is bitcoin's block 824496
//! (`namecoin-700000.hex`; taken from a public ElectrumX server of
//! Namecoin, `blockchain.block.header [700000]`).

use super::*;

const VECTOR: &str = include_str!("namecoin-700000.hex");

fn vector() -> ([u8; 80], AuxPow) {
    let bytes = unhex(VECTOR.trim()).unwrap();
    (
        bytes[..80].try_into().unwrap(),
        AuxPow::parse(&bytes[80..]).unwrap(),
    )
}

use super::testing::*;

fn easy() -> Target {
    let mut t = [0xff; 32];
    t[0] = 0x0f;
    t
}

fn pool(commitment: &Hash, target: &Target) -> PoolProof {
    pool_proof(commitment, 7, target)
}

#[test]
fn a_published_proof_of_namecoin_checks() {
    let (aux_header, auxpow) = vector();
    assert_eq!(
        (
            auxpow.coinbase.len(),
            auxpow.tx_path.len(),
            auxpow.aux_path.len(),
            auxpow.chain_index
        ),
        (269, 12, 4, 11)
    );
    let leaf = sha256d(&aux_header);
    let mut shown = leaf;
    shown.reverse();
    assert_eq!(
        hex(&shown),
        "77b3d22499600291facd63b24c30a70da6e4f295ae5214e4d90f0435bb11d4bd"
    );
    // The mark once, at byte 31 of the script, size 16, nonce 0, and
    // Namecoin (chain 1) at place 11.
    let script = coinbase_script(&auxpow.coinbase).unwrap();
    assert_eq!(script.len(), 87);
    assert_eq!(script.windows(4).position(|w| w == MAGIC), Some(31));
    let tag = aux_tag(script).unwrap();
    assert_eq!((tag.size, tag.nonce, slot(tag.nonce, 1, 4)), (16, 0, 11));
    // The whole check, with the block's hash where a commitment goes and
    // the target the block's own bits give.
    let bits = u32::from_le_bytes(aux_header[72..76].try_into().unwrap());
    assert_eq!(bits, 0x170674fa);
    let target = expand(bits);
    assert_eq!(compact(&target), bits);
    let header = auxpow.header;
    let proof = auxpow.into_proof();
    let mut parent = check(&proof, &leaf, 1, &target).unwrap();
    assert_eq!(parent, sha256d(&header));
    parent.reverse();
    assert_eq!(
        hex(&parent),
        "0000000000000000000103d4c16b080fb220c0b6ff17840607d4579567eb4777"
    );
    // Another chain's number is another place; another leaf is not under the root.
    assert_eq!(check(&proof, &leaf, 2, &target), Err(Refusal::AuxRoot));
    assert_eq!(check(&proof, &[7; 32], 1, &target), Err(Refusal::AuxRoot));
    // The parent's work is bitcoin's: far below Namecoin's target, and
    // not below a target a thousand times harder than bitcoin's.
    let mut hard = [0u8; 32];
    hard[12] = 1;
    assert_eq!(check(&proof, &leaf, 1, &hard), Err(Refusal::Work));
}

#[test]
fn a_witness_coinbase_is_stripped() {
    let (_, auxpow) = vector();
    let plain = &auxpow.coinbase;
    // The same transaction in the witness form: marker and flag after
    // the version, one stack of one 32-byte item before the lock time.
    let mut with = plain[..4].to_vec();
    with.extend_from_slice(&[0, 1]);
    with.extend_from_slice(&plain[4..plain.len() - 4]);
    with.push(1);
    with.push(32);
    with.extend_from_slice(&[0; 32]);
    with.extend_from_slice(&plain[plain.len() - 4..]);
    let (stripped, used) = transaction(&with).unwrap();
    assert_eq!((&stripped, used), (plain, with.len()));
    // Trailing bytes, a cut blob: not a proof.
    let bytes = unhex(VECTOR.trim()).unwrap();
    assert!(AuxPow::parse(&bytes[80..bytes.len() - 1]).is_none());
    let mut more = bytes[80..].to_vec();
    more.push(0);
    assert!(AuxPow::parse(&more).is_none());
}

#[test]
fn the_slot_is_namecoins() {
    // The wiki's form: uint32 arithmetic, one reduction at the end.
    let wiki = |nonce: u32, chain: u32, h: u32| {
        let mut rand = nonce;
        rand = rand.wrapping_mul(1103515245).wrapping_add(12345);
        rand = rand.wrapping_add(chain);
        rand = rand.wrapping_mul(1103515245).wrapping_add(12345);
        rand % (1u32 << h)
    };
    for (nonce, chain, h) in [
        (0, 1, 4),
        (0, 1, 0),
        (5, 7, 2),
        (0xffff_ffff, 0xffff_ffff, 30),
        (123456, 0x62, 5),
        (9, 0x8000_0000, 30),
    ] {
        assert_eq!(
            slot(nonce, chain, h),
            wiki(nonce, chain, h),
            "{nonce} {chain} {h}"
        );
    }
    assert_eq!(slot(77, 3, 0), 0);
}

#[test]
fn a_pool_proof_and_each_way_it_fails() {
    let c = commitment(&[1; 32], &[2; 32], 99);
    let target = easy();
    let good = pool(&c, &target);
    let hash = check(&Proof::Pool(good.clone()), &c, 7, &target).unwrap();
    assert_eq!(hash, sha256d(&good.header));
    let refused =
        |p: PoolProof, chain: u32, c: &Hash| check(&Proof::Pool(p), c, chain, &target).unwrap_err();

    // Another account's commitment, another chain's slot.
    assert_eq!(
        refused(good.clone(), 7, &commitment(&[1; 32], &[2; 32], 100)),
        Refusal::AuxRoot
    );
    assert_ne!(slot(5, 8, 2), slot(5, 7, 2));
    assert_eq!(refused(good.clone(), 8, &c), Refusal::AuxRoot);

    // Lengths.
    let mut p = good.clone();
    p.header.push(0);
    assert_eq!(refused(p, 7, &c), Refusal::HeaderLength);
    let mut p = good.clone();
    p.coinbase.resize(MAX_COINBASE + 1, 0);
    assert_eq!(refused(p, 7, &c), Refusal::CoinbaseLength);
    let mut p = good.clone();
    p.txPath.resize(MAX_TX_PATH + 1, [0; 32]);
    assert_eq!(refused(p, 7, &c), Refusal::PathLength);
    let mut p = good.clone();
    p.auxPath.resize(MAX_AUX_PATH + 1, [0; 32]);
    assert_eq!(refused(p, 7, &c), Refusal::PathLength);

    // A longer or shorter path to the root in the coinbase: the size says 4.
    let mut p = good.clone();
    p.auxPath.pop();
    assert_eq!(refused(p, 7, &c), Refusal::TreeSize);

    // A coinbase that is not the block's first transaction's bytes.
    let mut p = good.clone();
    *p.coinbase.last_mut().unwrap() ^= 1;
    assert_eq!(refused(p, 7, &c), Refusal::TxRoot);
    let mut p = good.clone();
    p.txPath.pop();
    assert_eq!(refused(p, 7, &c), Refusal::TxRoot);

    // Not a coinbase: two inputs, an input that spends something, the witness form.
    for (at, byte) in [(4, 2u8), (10, 1), (38, 0), (4, 0)] {
        let mut p = good.clone();
        p.coinbase[at] = byte;
        assert_eq!(refused(p, 7, &c), Refusal::Coinbase, "{at}");
    }

    // The work.
    let mut hard = [0u8; 32];
    hard[31] = 1;
    assert_eq!(check(&Proof::Pool(good), &c, 7, &hard), Err(Refusal::Work));
}

#[test]
fn two_marks_in_a_coinbase_are_refused() {
    // Two whole tags, each with a root our commitment is under: either
    // would pass alone.
    let (a, b) = (
        commitment(&[1; 32], &[2; 32], 1),
        commitment(&[1; 32], &[3; 32], 1),
    );
    let build = |script: Vec<u8>| {
        let coinbase = coinbase(&script);
        PoolProof {
            header: mine(&sha256d(&coinbase), &easy()),
            coinbase,
            txPath: vec![],
            auxPath: vec![],
        }
    };
    assert!(check(&Proof::Pool(build(tag(&a, 1, 0))), &a, 7, &easy()).is_ok());
    let mut both = tag(&a, 1, 0);
    both.extend(tag(&b, 1, 0));
    let p = build(both);
    assert_eq!(
        check(&Proof::Pool(p.clone()), &a, 7, &easy()),
        Err(Refusal::Magic)
    );
    assert_eq!(check(&Proof::Pool(p), &b, 7, &easy()), Err(Refusal::Magic));
    // A second mark alone, after a whole tag; no mark; a mark with too little after it.
    let mut again = tag(&a, 1, 0);
    again.extend_from_slice(&MAGIC);
    assert_eq!(aux_tag(&again), Err(Refusal::Magic));
    assert_eq!(aux_tag(&tag(&a, 1, 0)[4..]), Err(Refusal::Magic));
    assert_eq!(aux_tag(&tag(&a, 1, 0)[..43]), Err(Refusal::Magic));
    // The mark outside the script (in what follows it) is not read.
    let mut p = build(tag(&a, 1, 0));
    let at = p.coinbase.len() - 5;
    p.coinbase.splice(at..at, MAGIC);
    p.header = mine(&sha256d(&p.coinbase), &easy());
    assert!(check(&Proof::Pool(p), &a, 7, &easy()).is_ok());
}

#[test]
fn a_node_of_the_tree_is_not_a_coinbase() {
    // A block of four transactions. The node above the first two is 64
    // bytes: two hashes. Its second half is the miner's to choose (a
    // "sibling" needs no transaction behind it); here it is given every
    // advantage: the check is asked whether 64 bytes can ever be a
    // coinbase, with a path one level shorter.
    let c = commitment(&[1; 32], &[2; 32], 1);
    let real = coinbase(&tag(&c, 1, 0));
    let sibling = [0x55u8; 32];
    let mut interior = sha256d(&real).to_vec();
    interior.extend_from_slice(&sibling);
    assert_eq!(interior.len(), 64);
    let upper = [0x66u8; 32];
    let root = climb(&sha256d(&real), &[sibling, upper], 0);
    assert_eq!(
        climb(&sha256d(&interior), &[upper], 0),
        root,
        "the node hashes as a transaction would"
    );
    let header = mine(&root, &easy());
    let honest = PoolProof {
        header: header.clone(),
        coinbase: real,
        txPath: vec![sibling, upper],
        auxPath: vec![],
    };
    assert!(check(&Proof::Pool(honest), &c, 7, &easy()).is_ok());
    let forged = PoolProof {
        header,
        coinbase: interior,
        txPath: vec![upper],
        auxPath: vec![],
    };
    assert_eq!(
        check(&Proof::Pool(forged), &c, 7, &easy()),
        Err(Refusal::CoinbaseLength)
    );
}

#[test]
fn a_direct_proof_and_each_way_it_fails() {
    let (mine_c, other) = (
        commitment(&[1; 32], &[2; 32], 5),
        commitment(&[1; 32], &[2; 32], 6),
    );
    let header = mine(&mine_c, &easy());
    let proof = Proof::Direct(DirectProof {
        header: header.clone(),
    });
    assert_eq!(check(&proof, &mine_c, 7, &easy()), Ok(sha256d(&header)));
    // The root is some other account's commitment, another block's, another chain's.
    assert_eq!(check(&proof, &other, 7, &easy()), Err(Refusal::Commitment));
    assert_eq!(
        check(&proof, &commitment(&[1; 32], &[3; 32], 5), 7, &easy()),
        Err(Refusal::Commitment)
    );
    assert_eq!(
        check(&proof, &commitment(&[9; 32], &[2; 32], 5), 7, &easy()),
        Err(Refusal::Commitment)
    );
    // The same header as a pool's proof: its root would have to be the
    // double hash of a coinbase as well.
    let as_pool = PoolProof {
        header: header.clone(),
        coinbase: coinbase(&tag(&mine_c, 1, 0)),
        txPath: vec![],
        auxPath: vec![],
    };
    assert_eq!(
        check(&Proof::Pool(as_pool), &mine_c, 7, &easy()),
        Err(Refusal::TxRoot)
    );
    // And a pool's header as a direct proof.
    let p = pool(&mine_c, &easy());
    assert_eq!(
        check(
            &Proof::Direct(DirectProof { header: p.header }),
            &mine_c,
            7,
            &easy()
        ),
        Err(Refusal::Commitment)
    );
    assert_eq!(
        check(
            &Proof::Direct(DirectProof {
                header: header[..79].to_vec()
            }),
            &mine_c,
            7,
            &easy()
        ),
        Err(Refusal::HeaderLength)
    );
}

#[test]
fn the_commitment_and_the_comparison() {
    let c = commitment(&[0xaa; 32], &[0xbb; 32], 0x0102030405060708);
    let mut bytes = vec![0xaa; 32];
    bytes.extend_from_slice(&[0xbb; 32]);
    bytes.extend_from_slice(&[8, 7, 6, 5, 4, 3, 2, 1]);
    assert_eq!(c, sha256(&bytes));
    assert_eq!(
        block_num(&[
            0, 0, 1, 2, 9, 9, 9, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0
        ]),
        258
    );
    // A hash is a number with its LAST byte the most significant.
    let mut hash = [0u8; 32];
    hash[31] = 1;
    let mut target = [0u8; 32];
    target[0] = 1;
    assert!(meets(&hash, &target));
    hash[0] = 1;
    assert!(!meets(&hash, &target));
    target[31] = 1;
    assert!(meets(&hash, &target));
}

fn t(n: u128) -> Target {
    let mut out = [0u8; 32];
    out[16..].copy_from_slice(&n.to_be_bytes());
    out
}

#[test]
fn target_arithmetic_is_exact() {
    assert_eq!(mul_div(&t(1000), 10, 3), t(3333));
    assert_eq!(mul_div(&t(u128::MAX), 4, 1), {
        let mut out = [0xffu8; 32];
        out[..15].fill(0);
        out[15] = 3;
        out[31] = 0xfc;
        out
    });
    assert_eq!(
        mul_div(&MAX_TARGET, 4, 1),
        MAX_TARGET,
        "what does not fit is the largest"
    );
    assert_eq!(mul_div(&MAX_TARGET, 4, 4), MAX_TARGET);
    assert_eq!(mul_div(&MAX_TARGET, u64::MAX, u64::MAX), MAX_TARGET);
    assert_eq!(mul_div(&t(7), 1, 4), t(1));
    assert_eq!(mul_div(&t(3), 1, 4), t(0));
    // Compact form: rounded down, and back.
    for bits in [0x170674fa_u32, 0x1d00ffff, 0x207fffff, 0x03123456] {
        assert_eq!(compact(&expand(bits)), bits);
    }
    let mut exact = [0u8; 32];
    exact[4..9].copy_from_slice(&[0x12, 0x34, 0x56, 0x78, 0x9a]);
    let rounded = expand(compact(&exact));
    assert!(
        rounded < exact
            && rounded[4..7] == [0x12, 0x34, 0x56]
            && rounded[7..].iter().all(|b| *b == 0)
    );
    let mut top = [0u8; 32];
    top[0] = 0x80;
    assert_eq!(compact(&top), 0x21008000);
    assert_eq!(expand(0x21008000), top);
    assert!((expected_hashes(&easy()) - 16.0).abs() < 1e-9);
}

fn rules() -> Rules {
    // Ten proofs a window are wanted.
    Rules {
        window_blocks: 600,
        freshness: 120,
        proof_blocks: 60,
        easiest: t(1 << 100),
    }
}

#[test]
fn the_target_follows_the_closed_window_by_at_most_four_times() {
    let r = rules();
    let base = t(1_000_000);
    let known = |count| Known {
        target: base,
        count,
    };
    // As many proofs as wanted: no change. With no window two back: no change.
    assert_eq!(next_target(&r, &base, Some(&known(10))), base);
    assert_eq!(next_target(&r, &base, None), base);
    // Twice as many: half. Half as many: twice.
    assert_eq!(next_target(&r, &base, Some(&known(20))), t(500_000));
    assert_eq!(next_target(&r, &base, Some(&known(5))), t(2_000_000));
    // Exact, rounded down: 1,000,000 * 600 / (7 * 60).
    assert_eq!(next_target(&r, &base, Some(&known(7))), t(1_428_571));
    // A hundred times as many, a tenth, none: four times and no more.
    assert_eq!(next_target(&r, &base, Some(&known(1000))), t(250_000));
    assert_eq!(next_target(&r, &base, Some(&known(1))), t(4_000_000));
    assert_eq!(next_target(&r, &base, Some(&known(0))), t(4_000_000));
    // The step is from the window before; the rate from the closed one.
    // The closed window (target 1,000,000, 20 proofs) asks for 500,000;
    // from 4,000,000 that is further than four times: 1,000,000.
    assert_eq!(
        next_target(&r, &t(4_000_000), Some(&known(20))),
        t(1_000_000)
    );
    assert_eq!(next_target(&r, &t(600_000), Some(&known(20))), t(500_000));
    // Never above the easiest, never nothing.
    assert_eq!(next_target(&r, &r.easiest, Some(&known(0))), r.easiest);
    assert_eq!(
        next_target(
            &r,
            &t(1),
            Some(&Known {
                target: t(1),
                count: 1000
            })
        ),
        t(1)
    );
    assert_eq!(
        next_target(
            &r,
            &t(2),
            Some(&Known {
                target: t(2),
                count: 1000
            })
        ),
        t(1)
    );
}

#[test]
fn rolling_over_empty_windows_is_bounded_and_the_same_as_stepping() {
    let r = rules();
    let (before, at) = (
        Known {
            target: t(1000),
            count: 40,
        },
        Known {
            target: t(900),
            count: 5,
        },
    );
    // Step by step, with rows for every window.
    let mut seen = vec![before.clone(), at.clone()];
    for _ in 0..200 {
        let n = seen.len();
        let next = next_target(&r, &seen[n - 1].target, Some(&seen[n - 2]));
        seen.push(Known {
            target: next,
            count: 0,
        });
    }
    for steps in [1u32, 2, 3, 7, 60, 199] {
        let (a, b) = roll(&r, Some(before.clone()), at.clone(), steps);
        assert_eq!(
            (a.target, b.target),
            (seen[steps as usize].target, seen[steps as usize + 1].target),
            "{steps}"
        );
        assert_eq!(
            (b.count, if steps > 1 { a.count } else { 5 }),
            (0, if steps > 1 { 0 } else { 5 })
        );
    }
    assert_eq!(seen[2].target, t(250), "40 proofs where 10 were wanted: a quarter of the closed window's, within four times of 900");
    assert_eq!(
        seen[3].target,
        t(1000),
        "5 proofs at 900 ask for 1800; four times 250 is 1000"
    );
    assert_eq!(seen[4].target, t(4000));
    // Any number of windows later it is the easiest, and the loop ended early.
    let started = std::time::Instant::now();
    let (a, b) = roll(&r, Some(before), at.clone(), u32::MAX);
    assert_eq!((a.target, b.target), (r.easiest, r.easiest));
    assert!(started.elapsed().as_millis() < 1000);
    // Just started: one window known.
    let (a, b) = roll(&r, None, at.clone(), 1);
    assert_eq!((a, b.target), (at, t(900)));
}

#[test]
fn windows_and_freshness() {
    let r = Rules {
        window_blocks: 10,
        freshness: 4,
        proof_blocks: 2,
        easiest: MAX_TARGET,
    };
    assert!(r.valid());
    assert_eq!(
        (
            r.window_of(9),
            r.window_of(10),
            r.last_block(0),
            r.last_block(3)
        ),
        (0, 1, 9, 39)
    );
    // In block 20 the blocks 16 to 19 are fresh.
    assert!(
        r.fresh(19, 20)
            && r.fresh(16, 20)
            && !r.fresh(15, 20)
            && !r.fresh(20, 20)
            && !r.fresh(21, 20)
    );
    // Window 1 ends with block 19; block 19 is fresh up to block 23.
    assert!(!r.closed(1, 23) && r.closed(1, 24));
    for bad in [
        Rules {
            freshness: 11,
            ..r.clone()
        },
        Rules {
            freshness: 0,
            ..r.clone()
        },
        Rules {
            window_blocks: 0,
            ..r.clone()
        },
        Rules {
            proof_blocks: 0,
            ..r.clone()
        },
        Rules {
            easiest: [0; 32],
            ..r.clone()
        },
    ] {
        assert!(!bad.valid());
    }
    assert_eq!((r.note_step(), r.note_due()), (1, 2));
    let book = Rules {
        window_blocks: 600,
        freshness: 300,
        proof_blocks: 60,
        easiest: MAX_TARGET,
    };
    assert!(book.valid());
    assert_eq!((book.note_step(), book.note_due()), (38, 150));
    for freshness in 1..=700 {
        let r = Rules {
            window_blocks: 700,
            freshness,
            ..book.clone()
        };
        assert!(
            r.freshness / r.note_step() < NOTED_MOST as u32,
            "{freshness}"
        );
    }
}

#[test]
fn the_hash_rate_is_exact() {
    // A target of 2^248 - 1: 256 hashes a proof.
    let mut target = [0xffu8; 32];
    target[0] = 0;
    assert_eq!(hash_rate(&target, 0, 10), t(0));
    assert_eq!(hash_rate(&target, 1, 10), t(25), "256 / 10, rounded down");
    assert_eq!(hash_rate(&target, 7, 10), t(179), "1792 / 10");
    assert_eq!(hash_rate(&target, 10, 1), t(2560));
    // Bitcoin's first target (bits 1d00ffff), six proofs in 3600 blocks:
    // 6 * 2^256 / ((0xffff * 2^208 + 1) * 3600).
    let genesis = expand(0x1d00ffff);
    assert_eq!(
        hash_rate(&genesis, 6, 3600),
        t(7_158_388),
        "6 * 4295032833.000015 / 3600"
    );
    // The hardest target, the largest count: it fits; nothing overflows.
    assert_eq!(hash_rate(&t(0), 1, 1), MAX_TARGET, "2^256 does not fit");
    let mut half = [0u8; 32];
    half[0] = 0x80;
    assert_eq!(hash_rate(&t(1), 1, 1), half);
    assert_eq!(hash_rate(&t(1), u32::MAX, 1), MAX_TARGET);
    assert_eq!(hash_rate(&MAX_TARGET, u32::MAX, u32::MAX), t(1));
    assert_eq!(hash_rate(&MAX_TARGET, 5, 6), t(0));
}

#[test]
fn the_share_of_bitcoins_hash_rate_is_exact() {
    let bitcoin = expand(0x170674fa);
    // The same target as bitcoin's, one proof in 600 blocks of a second: as much hash power.
    assert_eq!(hash_share(&bitcoin, 1, 600, &bitcoin), 1_000_000_000);
    assert_eq!(hash_share(&bitcoin, 3, 600, &bitcoin), 3_000_000_000);
    assert_eq!(
        hash_share(&bitcoin, 1, 601, &bitcoin),
        998_336_106,
        "rounded down"
    );
    assert_eq!(hash_share(&bitcoin, 0, 600, &bitcoin), 0);
    // A target 2^32 times easier, ten proofs in 600 blocks: ten parts in 2^32, in parts per billion.
    let mut easier = [0u8; 32];
    easier[5..9].copy_from_slice(&[0x06, 0x74, 0xfa, 0x00]);
    easier[9..].fill(0);
    assert_eq!(
        hash_share(&easier, 10, 600, &bitcoin),
        2,
        "10 / 2^32 = 2.3 parts per billion"
    );
    // A browser's faucet beside bitcoin: nothing, and said as 0 parts per billion.
    let mut faucet = [0xffu8; 32];
    faucet[..3].fill(0);
    faucet[2] = 0x03;
    assert_eq!(hash_share(&faucet, 100, 20, &bitcoin), 0);
    // More than fits: the largest.
    assert_eq!(hash_share(&t(1), u32::MAX, 1, &MAX_TARGET), u64::MAX);
    // Bitcoin's first target against itself with twice the proofs in half the time.
    let first = expand(0x1d00ffff);
    assert_eq!(hash_share(&first, 2, 300, &first), 4_000_000_000);
}

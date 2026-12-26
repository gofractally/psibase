//! Authenticated deployment checkpoints for a stable single-producer chain.
//!
//! Enroll the chain and producer from a trusted channel, never from the
//! deployment response. Psibase signs a block ID, not a separate chain ID.
//! Establish ancestry with a known checkpoint and verify each successor.
//! A fresh checkpoint may begin a session without history only when the
//! enrolled producer key and consensus are trusted exclusively for this chain.

use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
use psibase::{
    AccountNumber, BlockInfo, BlockSignatureInfo, Checksum256, ConsensusData, JointConsensus,
};
use serde::{Deserialize, Serialize};

// Wall time, not the server's Date header. The allowances do not add:
// the oldest accepted timestamp is exactly MAX_AGE seconds behind now.
const MAX_AGE: u64 = 90;
const FUTURE_SKEW: u64 = 5;
// A stable header has no code or producer changes, so only a few hundred bytes.
const MAX_HEADER_BYTES: usize = 4096;

/// Independent, trusted enrollment for verify-r1, not fields supplied by a site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    pub chain: Checksum256,
    pub consensus: Checksum256,
    pub producer: AccountNumber,
    /// DER SubjectPublicKeyInfo in the enrolled producer's verify-r1 claim.
    pub spki: Vec<u8>,
}

impl Pin {
    pub fn from_consensus(chain: Checksum256, trusted: &JointConsensus) -> Result<Self, String> {
        let current = &trusted.current;
        let ConsensusData::CftConsensus(cft) = &current.data else {
            return Err("Expected a single-producer CFT consensus".into());
        };
        let [producer] = cft.producers.as_slice() else {
            return Err("Expected exactly one producer".into());
        };
        if trusted.next.is_some()
            || current.aggregateFinality.is_some()
            || producer.finality.is_some()
        {
            return Err("Unsupported consensus transition or finality scheme".into());
        }
        if producer.auth.service != psibase::VERIFY_R1
            || !current
                .services
                .iter()
                .any(|s| s.codeNum == psibase::VERIFY_R1 && s.codeHash != [0; 32])
        {
            return Err("Expected an active verify-r1 producer claim".into());
        }
        // Same commitment written by BlockContext::write_revision.
        let pin = Self {
            chain,
            consensus: psibase::sha256(&psibase::psio::to_pssz(trusted)),
            producer: producer.name,
            spki: producer.auth.rawData.clone(),
        };
        pin.key()?;
        Ok(pin)
    }

    fn key(&self) -> Result<VerifyingKey, String> {
        if self.producer.value == 0 || self.chain == [0; 32] || self.consensus == [0; 32] {
            return Err("Missing trusted deployment chain, producer or consensus".into());
        }
        let point = psibase::ec_point(&self.spki, psibase::KeyType::Secp256r1)
            .ok_or("Expected a verify-r1 public key")?;
        VerifyingKey::from_sec1_bytes(point).map_err(|_| "Invalid producer public key".into())
    }
}

/// Store atomically in the trusted profile, separately for each pin, after
/// validating the complete response. Concurrent requests must compare with
/// the latest saved value again before advancing the high-water mark.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    pub chain: Checksum256,
    pub number: u32,
    pub id: Checksum256,
    pub time: u32,
    pub root: Checksum256,
}

fn authenticated(
    pin: &Pin,
    chain: &Checksum256,
    header: &[u8],
    signature: &[u8],
) -> Result<(Checkpoint, Checksum256), String> {
    if *chain != pin.chain {
        return Err("Wrong deployment chain".into());
    }
    if header.len() > MAX_HEADER_BYTES || signature.len() != 64 {
        return Err("Invalid deployment header or signature length".into());
    }
    // Use the same canonical PSSZ checks and ID as the node. authCode is
    // excluded from block IDs and is never accepted by this fixed pin.
    let info = BlockInfo::from_packed(header).map_err(|_| "Invalid deployment block header")?;
    let h = &info.header;
    if h.producer != pin.producer || h.consensusState != pin.consensus {
        return Err("Unexpected producer or consensus".into());
    }
    if h.newConsensus.is_some() || h.authCode.is_some() {
        return Err("Producer or verification changes require new enrollment".into());
    }
    // A stable, single-producer block commits itself in write_revision.
    // A merely proposed head or a transition cannot serve as a receipt.
    if h.blockNum <= 2
        || h.commitNum != h.blockNum
        || psibase::get_block_num(&h.previous) != h.blockNum - 1
        || h.time.ticks() == u32::MAX
    {
        return Err("Invalid or uncommitted single-producer header".into());
    }
    let root = h
        .deploymentRoot
        .filter(|r| *r != [0; 32])
        .ok_or("Block has no deployment commitment")?;
    // verify-r1 uses a fixed-size low-S P-256 signature on SHA-256 of
    // BlockSignatureInfo. Verifier hashes that preimage exactly once.
    let sig = Signature::from_slice(signature).map_err(|_| "Invalid producer signature")?;
    if sig.normalize_s().is_some() {
        return Err("Noncanonical producer signature".into());
    }
    pin.key()?
        .verify(BlockSignatureInfo::new(&info.blockId).as_ref(), &sig)
        .map_err(|_| "Producer signature verification failed")?;
    Ok((
        Checkpoint {
            chain: pin.chain,
            number: h.blockNum,
            id: info.blockId,
            time: h.time.ticks(),
            root,
        },
        h.previous,
    ))
}

impl Checkpoint {
    fn advances(&self, parent: &Checksum256, old: &Self, allow_gap: bool) -> Result<(), String> {
        if self.chain != old.chain || psibase::get_block_num(&old.id) != old.number {
            return Err("Invalid saved deployment checkpoint".into());
        }
        let distance = self
            .number
            .checked_sub(old.number)
            .ok_or("Deployment rollback")?;
        if distance == 0 {
            return Err("Conflicting or repeated deployment checkpoint".into());
        }
        // Valid block times advance by at least one tick (second) per block.
        if self
            .time
            .checked_sub(old.time)
            .is_none_or(|elapsed| elapsed < distance)
        {
            return Err("Deployment block time did not advance".into());
        }
        if distance == 1 {
            if parent != &old.id {
                return Err("Deployment block has a different parent".into());
            }
        } else if !allow_gap {
            return Err("Missing intermediate deployment headers".into());
        }
        Ok(())
    }

    fn fresh(&self, now: u64) -> Result<(), String> {
        let time = u64::from(self.time);
        if time > now.saturating_add(FUTURE_SKEW) {
            return Err("Deployment block is too far in the future".into());
        }
        if now.saturating_sub(time) > MAX_AGE {
            return Err("Deployment block is stale".into());
        }
        Ok(())
    }
}

/// Verify exactly one historical link, without requiring old blocks to be
/// recent. Never serve a deployment or persist this result before checking a
/// fresh tip with `verify`. No duplicate or skipped block is allowed here.
pub fn verify_link(
    pin: &Pin,
    chain: &Checksum256,
    header: &[u8],
    signature: &[u8],
    previous: &Checkpoint,
) -> Result<Checkpoint, String> {
    let (next, parent) = authenticated(pin, chain, header, signature)?;
    next.advances(&parent, previous, false)?;
    Ok(next)
}

/// Verify a fresh tip, accepting the same signed block for independent
/// queries, or exactly one direct successor of the saved checkpoint.
pub fn verify(
    pin: &Pin,
    chain: &Checksum256,
    header: &[u8],
    signature: &[u8],
    previous: Option<&Checkpoint>,
    now: u64,
) -> Result<Checkpoint, String> {
    let (next, parent) = authenticated(pin, chain, header, signature)?;
    next.fresh(now)?;
    if let Some(old) = previous.filter(|old| **old != next) {
        next.advances(&parent, old, false)?;
    }
    Ok(next)
}

/// For an independently trusted chain-specific producer only. This checks
/// freshness and rollback across gaps. It does not prove ancestry across a
/// gap. For a checkpoint-based trust model, always use verify_link + verify.
pub fn verify_current(
    pin: &Pin,
    chain: &Checksum256,
    header: &[u8],
    signature: &[u8],
    previous: Option<&Checkpoint>,
    now: u64,
) -> Result<Checkpoint, String> {
    let (next, parent) = authenticated(pin, chain, header, signature)?;
    next.fresh(now)?;
    if let Some(old) = previous.filter(|old| **old != next) {
        next.advances(&parent, old, true)?;
    }
    Ok(next)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use p256::{
        ecdsa::{signature::Signer, SigningKey},
        elliptic_curve::rand_core,
        pkcs8::EncodePublicKey,
    };
    use psibase::{
        psio::to_pssz, BlockHeader, BlockHeaderAuthAccount, BlockTime, CftConsensus, Claim,
        Producer, VERIFY_R1,
    };

    const CHAIN: Checksum256 = [0x8b; 32];
    const NOW: u64 = 1_780_000_000;

    pub(crate) struct Chain {
        signer: SigningKey,
        pub(crate) pin: Pin,
        pub(crate) consensus: JointConsensus,
    }

    impl Chain {
        pub(crate) fn new() -> Self {
            let signer = SigningKey::random(&mut rand_core::OsRng);
            let spki = signer.verifying_key().to_public_key_der().unwrap();
            let producer = Producer {
                name: AccountNumber::from_exact("lab").unwrap(),
                auth: Claim {
                    service: VERIFY_R1,
                    rawData: spki.as_bytes().to_vec(),
                },
                finality: None,
            };
            let mut consensus = JointConsensus::default();
            consensus.current.data = ConsensusData::CftConsensus(CftConsensus {
                producers: vec![producer],
            });
            consensus.current.services.push(BlockHeaderAuthAccount {
                codeNum: VERIFY_R1,
                codeHash: [0x34; 32],
                ..Default::default()
            });
            let pin = Pin::from_consensus(CHAIN, &consensus).unwrap();
            Self {
                signer,
                pin,
                consensus,
            }
        }

        pub(crate) fn head(&self) -> BlockHeader {
            let mut previous = [3; 32];
            previous[..4].copy_from_slice(&100u32.to_be_bytes());
            BlockHeader {
                previous,
                previousDelta: Some(Default::default()),
                blockNum: 101,
                commitNum: 101,
                producer: self.pin.producer,
                time: BlockTime::from_ticks(NOW as u32),
                consensusState: self.pin.consensus,
                deploymentRoot: Some([1; 32]),
                ..Default::default()
            }
        }

        pub(crate) fn sign(&self, h: &BlockHeader) -> Vec<u8> {
            let sig: Signature = self
                .signer
                .sign(BlockSignatureInfo::new(&psibase::block_id(h)).as_ref());
            sig.normalize_s().unwrap_or(sig).to_bytes().to_vec()
        }

        fn read(&self, h: &BlockHeader, old: Option<&Checkpoint>) -> Result<Checkpoint, String> {
            verify(&self.pin, &CHAIN, &to_pssz(h), &self.sign(h), old, NOW)
        }
    }

    #[test]
    fn canonical_header_authenticates_the_deployment_root() {
        let c = Chain::new();
        let h = c.head();
        let bytes = to_pssz(&h);
        let sig = c.sign(&h);
        let check = |b: &[u8], s: &[u8]| verify(&c.pin, &CHAIN, b, s, None, NOW);
        let ok = check(&bytes, &sig).unwrap();
        assert_eq!(ok.id, psibase::block_id(&h));
        assert_eq!(ok.root, h.deploymentRoot.unwrap());
        let saved = serde_json::to_vec(&ok).unwrap();
        assert_eq!(serde_json::from_slice::<Checkpoint>(&saved).unwrap(), ok);
        assert_eq!(c.read(&h, Some(&ok)).unwrap(), ok);
        assert!(check(&bytes, &sig[..63]).is_err());
        let mut modified = sig.clone();
        modified[8] ^= 1;
        assert!(check(&bytes, &modified).is_err());
        let mut junk = bytes.clone();
        junk.push(0);
        assert!(check(&junk, &sig).is_err());
        let mut changed = h.clone();
        changed.deploymentRoot = Some([2; 32]);
        assert!(check(&to_pssz(&changed), &sig).is_err());
        assert!(verify(&c.pin, &[9; 32], &bytes, &sig, None, NOW).is_err());
        let mut pin = c.pin.clone();
        pin.spki = Chain::new().pin.spki;
        assert!(verify(&pin, &CHAIN, &bytes, &sig, None, NOW).is_err());
    }

    #[test]
    fn signed_but_uncommitted_or_unsupported_headers_fail() {
        let c = Chain::new();
        let h = c.head();
        for bad in [
            BlockHeader {
                commitNum: h.blockNum - 1,
                ..h.clone()
            },
            BlockHeader {
                commitNum: h.blockNum + 1,
                ..h.clone()
            },
            BlockHeader {
                producer: AccountNumber::default(),
                ..h.clone()
            },
            BlockHeader {
                consensusState: [4; 32],
                ..h.clone()
            },
            BlockHeader {
                newConsensus: Some(c.consensus.current.clone()),
                ..h.clone()
            },
            BlockHeader {
                authCode: Some(vec![]),
                ..h.clone()
            },
            BlockHeader {
                deploymentRoot: None,
                ..h.clone()
            },
            BlockHeader {
                previous: [0; 32],
                ..h.clone()
            },
            BlockHeader {
                deploymentRoot: Some([0; 32]),
                ..h
            },
        ] {
            assert!(c.read(&bad, None).is_err());
        }
    }

    #[test]
    fn old_or_future_blocks_expire_even_when_already_seen() {
        let c = Chain::new();
        let h = c.head();
        let saved = c.read(&h, None).unwrap();
        let check = |now| verify(&c.pin, &CHAIN, &to_pssz(&h), &c.sign(&h), Some(&saved), now);
        assert!(check(NOW + MAX_AGE).is_ok());
        assert!(check(NOW + MAX_AGE + 1).is_err());
        assert!(check(NOW - FUTURE_SKEW).is_ok());
        assert!(check(NOW - FUTURE_SKEW - 1).is_err());
        assert!(check(u64::MAX).is_err());
    }

    #[test]
    fn rollback_forks_and_gaps_are_distinct() {
        let c = Chain::new();
        let h = c.head();
        let anchor = c.read(&h, None).unwrap();
        let mut newer = h.clone();
        newer.previous = anchor.id;
        newer.blockNum += 1;
        newer.commitNum = newer.blockNum;
        assert!(c.read(&newer, Some(&anchor)).is_err());
        newer.time = BlockTime::from_ticks(anchor.time + 1);
        let valid = c.read(&newer, Some(&anchor)).unwrap();
        assert!(c.read(&h, Some(&valid)).is_err());
        let mut fork = newer.clone();
        fork.previous[21] ^= 1;
        assert!(c.read(&fork, Some(&anchor)).is_err());
        assert!(c.read(&fork, Some(&valid)).is_err());
        let mut tip = newer.clone();
        tip.previous = valid.id;
        tip.blockNum += 1;
        tip.commitNum = tip.blockNum;
        tip.time = BlockTime::from_ticks(valid.time + 1);
        assert!(c.read(&tip, Some(&anchor)).is_err());
        let observed = verify_current(
            &c.pin,
            &CHAIN,
            &to_pssz(&tip),
            &c.sign(&tip),
            Some(&anchor),
            NOW,
        )
        .unwrap();
        let link = |h: &BlockHeader| verify_link(&c.pin, &CHAIN, &to_pssz(h), &c.sign(h), &anchor);
        assert!(link(&h).is_err());
        assert!(link(&tip).is_err());
        let middle = link(&newer).unwrap();
        assert_eq!(middle, valid);
        assert_eq!(observed, c.read(&tip, Some(&middle)).unwrap());
        assert!(verify_current(
            &c.pin,
            &CHAIN,
            &to_pssz(&fork),
            &c.sign(&fork),
            Some(&anchor),
            NOW
        )
        .is_err());
        assert!(verify_current(
            &c.pin,
            &CHAIN,
            &to_pssz(&h),
            &c.sign(&h),
            Some(&observed),
            NOW
        )
        .is_err());
    }

    #[test]
    fn enrollment_rejects_transitions_alternate_claims_and_multiple_producers() {
        let mut consensus = Chain::new().consensus;
        let check = |j: &JointConsensus| Pin::from_consensus(CHAIN, j);
        consensus.next = Some(Default::default());
        assert!(check(&consensus).is_err());
        consensus.next = None;
        consensus.current.aggregateFinality = Some(VERIFY_R1);
        assert!(check(&consensus).is_err());
        consensus.current.aggregateFinality = None;
        let mut producer = consensus.current.data.producers()[0].clone();
        let mut producers =
            |v| consensus.current.data = ConsensusData::CftConsensus(CftConsensus { producers: v });
        producers(vec![producer.clone(), producer.clone()]);
        assert!(check(&consensus).is_err());
        producer.auth.service = psibase::VERIFY_K1;
        consensus.current.data = ConsensusData::CftConsensus(CftConsensus {
            producers: vec![producer],
        });
        assert!(check(&consensus).is_err());
        consensus.current.data = ConsensusData::BftConsensus(Default::default());
        assert!(check(&consensus).is_err());
    }
}

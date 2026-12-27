//! Ethereum evidence verified without objective state. Consumers must bind every
//! fact to their own network, trusted checkpoint and replay-protected state.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
pub type Result<T> = std::result::Result<T, String>;
pub type Hash = [u8; 32];
pub const PERIOD: u64 = 8192;
pub const MAX_WITNESS: usize = 196_608;
/// The account of the validator that checks a [`Witness`]: the relay's
/// sub-account 255, where a deploy puts `server/ethrelay-validate.wasm`. A claim of a
/// transaction names it; it runs only once the network has set its
/// `isVerify` flag.
pub const VALIDATOR: &str = "ethrelay+255";
pub fn ensure(ok: bool, message: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(message.into())
    }
}
pub fn bytes<const N: usize>(s: &str) -> Result<[u8; N]> {
    hex::decode(s.strip_prefix("0x").unwrap_or(s))
        .map_err(|e| e.to_string())?
        .try_into()
        .map_err(|_| format!("Expected {N} bytes"))
}
/// The `N` bytes `s` writes, when it writes them the ONE way a schedule
/// does: 2N lower-case hex digits and nothing else. A schedule's hash is
/// over its text (`Network::root`), so a value has one text there:
/// "0x07000000" and "0700000A" are not taken for "07000000" and "0700000a",
/// which would be the same fork under three hashes.
pub fn plain<const N: usize>(s: &str) -> Result<[u8; N]> {
    ensure(
        s.len() == 2 * N && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        "Fork schedule hex form",
    )?;
    bytes(s)
}
pub fn hash(data: &[u8]) -> Hash {
    Sha256::digest(data).into()
}
pub fn keccak(data: &[u8]) -> Hash {
    sha3::Keccak256::digest(data).into()
}
pub fn hex(data: impl AsRef<[u8]>) -> String {
    hex::encode(data)
}
pub fn json_hash<T: Serialize>(value: &T) -> Hash {
    hash(&serde_json::to_vec(value).unwrap())
}
pub fn pair(a: Hash, b: Hash) -> Hash {
    let mut d = [0; 64];
    d[..32].copy_from_slice(&a);
    d[32..].copy_from_slice(&b);
    hash(&d)
}
pub fn uint(n: u64) -> Hash {
    let mut r = [0; 32];
    r[..8].copy_from_slice(&n.to_le_bytes());
    r
}
pub fn tree(mut leaves: Vec<Hash>) -> Hash {
    leaves.resize(leaves.len().max(1).next_power_of_two(), [0; 32]);
    while leaves.len() > 1 {
        leaves = leaves.chunks_exact(2).map(|p| pair(p[0], p[1])).collect();
    }
    leaves[0]
}
pub fn branch(mut leaf: Hash, siblings: &[String], mut gindex: u64, root: Hash) -> Result<()> {
    ensure(
        gindex > 1 && siblings.len() == (63 - gindex.leading_zeros()) as usize,
        "Merkle branch length",
    )?;
    for sibling in siblings {
        let s = bytes(sibling)?;
        leaf = if gindex & 1 == 1 {
            pair(s, leaf)
        } else {
            pair(leaf, s)
        };
        gindex >>= 1;
    }
    ensure(leaf == root, "Merkle branch mismatch")
}
/// Where a fork keeps what a proof shows: the positions (generalized
/// indices) of the finalized root and of the sync committees in its beacon
/// state, and the form of the execution part of a witness
/// ([`ExecutionProof`]). Deneb's are Deneb's; Electra's serve Electra and
/// Fulu; Gloas's serve Gloas. A schedule never goes back to an earlier one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layout {
    Deneb,
    Electra,
    Gloas,
}
impl Layout {
    /// `finalized_checkpoint.root` in the beacon state.
    pub fn finalized_root(self) -> u64 {
        match self {
            Self::Deneb => 105,
            Self::Electra => 169,
            Self::Gloas => 735,
        }
    }
    /// `current_sync_committee` in the beacon state.
    pub fn current_committee(self) -> u64 {
        match self {
            Self::Deneb => 54,
            Self::Electra => 86,
            Self::Gloas => 2945,
        }
    }
    /// `next_sync_committee` in the beacon state.
    pub fn next_committee(self) -> u64 {
        match self {
            Self::Deneb => 55,
            Self::Electra => 87,
            Self::Gloas => 2946,
        }
    }
}
/// `execution_payload` in a beacon block body before Gloas.
pub const EXECUTION_PAYLOAD: u64 = 25;
/// `signed_execution_payload_bid.message.parent_block_hash` in a Gloas
/// beacon block body: the hash of the execution block the beacon block
/// BUILDS ON. A Gloas body holds no payload of its own.
pub const BUILT_ON_BLOCK_HASH: u64 = 2856;
/// A fork of the schedule: from `epoch` on, a signature's domain carries
/// `version` and proofs have `layout`.
///
/// As JSON it is what it was before Gloas, `{"epoch", "version",
/// "electra"}`, and a Gloas fork says `"gloas": true` beside `"electra":
/// true`. So a schedule written before Gloas reads, is written and hashes
/// (`Network::root`) as it always did.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(try_from = "ForkJson", into = "ForkJson")]
pub struct Fork {
    pub epoch: u64,
    pub version: String,
    pub layout: Layout,
}
impl Fork {
    /// The fork of the version `version`, written the one way a schedule
    /// writes a version (`plain`). A fork that is not read from a
    /// schedule's text is made by this and by nothing else.
    pub fn new(epoch: u64, version: [u8; 4], layout: Layout) -> Self {
        Self {
            epoch,
            version: hex(version),
            layout,
        }
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ForkJson {
    epoch: u64,
    version: String,
    electra: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    gloas: bool,
}
impl TryFrom<ForkJson> for Fork {
    type Error = String;
    fn try_from(f: ForkJson) -> Result<Self> {
        Ok(Self {
            epoch: f.epoch,
            version: f.version,
            layout: match (f.electra, f.gloas) {
                (false, false) => Layout::Deneb,
                (true, false) => Layout::Electra,
                (true, true) => Layout::Gloas,
                (false, true) => return Err("A Gloas fork is after Electra".into()),
            },
        })
    }
}
impl From<Fork> for ForkJson {
    fn from(f: Fork) -> Self {
        Self {
            epoch: f.epoch,
            version: f.version,
            electra: f.layout >= Layout::Electra,
            gloas: f.layout == Layout::Gloas,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Network {
    pub genesis_root: String,
    pub genesis_time: u64,
    pub forks: Vec<Fork>,
}
impl Network {
    pub fn validate(&self) -> Result<()> {
        let _: Hash = plain(&self.genesis_root)?;
        ensure(
            !self.forks.is_empty() && self.forks.len() <= 16,
            "Fork schedule limit",
        )?;
        for (i, f) in self.forks.iter().enumerate() {
            let _: [u8; 4] = plain(&f.version)?;
            ensure(
                i == 0
                    || (f.epoch > self.forks[i - 1].epoch && f.layout >= self.forks[i - 1].layout),
                "Fork schedule order",
            )?;
        }
        Ok(())
    }
    pub fn fork(&self, slot: u64) -> Result<&Fork> {
        self.forks
            .iter()
            .rev()
            .find(|f| f.epoch <= slot / 32)
            .ok_or_else(|| "Unsupported pre-Deneb fork".into())
    }
    /// This schedule with the forks still AHEAD of `slot` set to `ahead`.
    /// A fork has BEGUN at `slot` when its first slot (`epoch * 32`) is
    /// `slot` or before it: it is the fork of that slot or of an earlier
    /// one (`fork`). Every fork that has begun stays as it is, and `ahead`
    /// follows them; each fork of `ahead` begins after `slot`. So `ahead`
    /// adds a fork, changes one that has not begun, or, by leaving it out,
    /// takes one back. It cannot change a fork that has begun, the genesis
    /// root or the genesis time. The result is a schedule `validate` takes.
    ///
    /// `begun` is how many forks the caller holds to have begun. It must be
    /// this schedule's own count at `slot`. Otherwise a caller who is late
    /// by one slot would be answered as if its list had done what it
    /// meant: a list that leaves out a fork that began a moment ago takes
    /// nothing back, and one that names it at a later epoch adds a fork
    /// nobody meant.
    pub fn with_forks_ahead(&self, slot: u64, begun: usize, ahead: Vec<Fork>) -> Result<Self> {
        let epoch = slot / 32;
        let mut forks: Vec<Fork> = self
            .forks
            .iter()
            .filter(|f| f.epoch <= epoch)
            .cloned()
            .collect();
        if forks.len() != begun {
            return Err(format!(
                "Forks that have begun: {}, not {begun}",
                forks.len()
            ));
        }
        ensure(
            ahead.iter().all(|f| f.epoch > epoch),
            "A fork that has begun cannot be set",
        )?;
        forks.extend(ahead);
        let network = Self {
            genesis_root: self.genesis_root.clone(),
            genesis_time: self.genesis_time,
            forks,
        };
        network.validate()?;
        Ok(network)
    }
    pub fn root(&self) -> String {
        hex(json_hash(self))
    }
    pub fn slot(&self, now: u64) -> Result<u64> {
        Ok(now
            .checked_sub(self.genesis_time)
            .ok_or("Before Ethereum genesis")?
            / 12)
    }
    pub fn signing_root(&self, header: &Beacon, signature_slot: u64) -> Result<Hash> {
        let fork = self.fork(signature_slot.saturating_sub(1))?;
        let mut version = [0; 32];
        version[..4].copy_from_slice(&bytes::<4>(&fork.version)?);
        let data = pair(version, bytes(&self.genesis_root)?);
        let mut domain = [0; 32];
        domain[..4].copy_from_slice(&[7, 0, 0, 0]);
        domain[4..].copy_from_slice(&data[..28]);
        Ok(pair(header.root()?, domain))
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Beacon {
    pub slot: u64,
    pub proposer_index: u64,
    pub parent_root: String,
    pub state_root: String,
    pub body_root: String,
}
impl Beacon {
    pub fn root(&self) -> Result<Hash> {
        Ok(tree(vec![
            uint(self.slot),
            uint(self.proposer_index),
            bytes(&self.parent_root)?,
            bytes(&self.state_root)?,
            bytes(&self.body_root)?,
        ]))
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Committee {
    pub pubkeys: Vec<String>,
    pub aggregate_pubkey: String,
}
impl Committee {
    pub fn root(&self) -> Result<Hash> {
        ensure(self.pubkeys.len() == 512, "Sync committee size")?;
        fn pk(s: &str) -> Result<Hash> {
            let p = bytes::<48>(s)?;
            let mut tail = [0; 32];
            tail[..16].copy_from_slice(&p[32..]);
            Ok(pair(p[..32].try_into().unwrap(), tail))
        }
        Ok(pair(
            tree(self.pubkeys.iter().map(|p| pk(p)).collect::<Result<_>>()?),
            pk(&self.aggregate_pubkey)?,
        ))
    }
}
/// The execution part of a witness BEFORE Gloas: the beacon block's own
/// execution payload header, under its body root at [`EXECUTION_PAYLOAD`].
///
/// SSZ roots of all 17 Deneb ExecutionPayloadHeader fields. Only authenticated
/// facts needed by consumers are extracted; other fields remain committed roots.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Execution {
    pub fields: Vec<String>,
    pub branch: Vec<String>,
}
/// The execution part of a witness FROM Gloas: the header (RLP, as
/// [`Witness::Header`] carries one) of the execution block the beacon
/// block builds on, whose hash is under the body root at
/// [`BUILT_ON_BLOCK_HASH`]. A Gloas light-client header proves that hash
/// and nothing more of the block, so the facts are read from the header
/// itself, which must hash to it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuiltOn {
    pub header: String,
    pub branch: Vec<String>,
}
impl BuiltOn {
    pub fn check(&self, beacon: &Beacon) -> Result<ExecutionFact> {
        let fact = execution_header(&self.header)?;
        branch(
            bytes(&fact.block_hash)?,
            &self.branch,
            BUILT_ON_BLOCK_HASH,
            bytes(&beacon.body_root)?,
        )?;
        Ok(fact)
    }
}
/// The execution part of a witness, in one of its two forms. As JSON it is
/// the form itself, `{"fields", "branch"}` or `{"header", "branch"}`: a
/// witness written before Gloas reads as it always did.
///
/// Which form a beacon header takes follows the fork of ITS slot, and the
/// other one is refused: the two are under different places of the body
/// root, and a body of one fork is not to be read by the rule of another.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(try_from = "ExecutionJson", into = "ExecutionJson")]
pub enum ExecutionProof {
    Payload(Execution),
    BuiltOn(BuiltOn),
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExecutionJson {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fields: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    header: Option<String>,
    branch: Vec<String>,
}
impl TryFrom<ExecutionJson> for ExecutionProof {
    type Error = String;
    fn try_from(e: ExecutionJson) -> Result<Self> {
        let branch = e.branch;
        match (e.fields, e.header) {
            (Some(fields), None) => Ok(Self::Payload(Execution { fields, branch })),
            (None, Some(header)) => Ok(Self::BuiltOn(BuiltOn { header, branch })),
            _ => Err("An execution proof is either `fields` or `header`, with `branch`".into()),
        }
    }
}
impl From<ExecutionProof> for ExecutionJson {
    fn from(e: ExecutionProof) -> Self {
        match e {
            ExecutionProof::Payload(e) => Self {
                fields: Some(e.fields),
                header: None,
                branch: e.branch,
            },
            ExecutionProof::BuiltOn(e) => Self {
                fields: None,
                header: Some(e.header),
                branch: e.branch,
            },
        }
    }
}
impl ExecutionProof {
    /// The execution block that `beacon` commits to, where `layout` is the
    /// layout of the fork of `beacon`'s slot.
    pub fn check(&self, beacon: &Beacon, layout: Layout) -> Result<ExecutionFact> {
        match (self, layout) {
            (Self::Payload(e), Layout::Deneb | Layout::Electra) => e.check(beacon),
            (Self::BuiltOn(e), Layout::Gloas) => e.check(beacon),
            (Self::Payload(_), Layout::Gloas) => Err(
                "A Gloas slot has no execution payload header: prove the header it builds on"
                    .into(),
            ),
            (Self::BuiltOn(_), _) => {
                Err("Before Gloas the execution proof is the payload header".into())
            }
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ExecutionFact {
    pub block_hash: String,
    pub parent_hash: String,
    pub state_root: String,
    pub receipts_root: String,
    pub block_number: u64,
}
impl Execution {
    pub fn check(&self, beacon: &Beacon) -> Result<ExecutionFact> {
        ensure(self.fields.len() == 17, "Deneb payload field count")?;
        let fields = self
            .fields
            .iter()
            .map(|f| bytes(f))
            .collect::<Result<Vec<Hash>>>()?;
        branch(
            tree(fields.clone()),
            &self.branch,
            EXECUTION_PAYLOAD,
            bytes(&beacon.body_root)?,
        )?;
        ensure(
            fields[6][8..].iter().all(|b| *b == 0),
            "SSZ block number overflow",
        )?;
        Ok(ExecutionFact {
            block_hash: hex(fields[12]),
            parent_hash: hex(fields[0]),
            state_root: hex(fields[2]),
            receipts_root: hex(fields[3]),
            block_number: u64::from_le_bytes(fields[6][..8].try_into().unwrap()),
        })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bootstrap {
    pub network: Network,
    pub header: Beacon,
    pub committee: Committee,
    pub committee_branch: Vec<String>,
    pub execution: ExecutionProof,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    pub network: Network,
    pub committee: Committee,
    pub attested: Beacon,
    pub finalized: Beacon,
    pub finality_branch: Vec<String>,
    pub signature_slot: u64,
    pub bits: String,
    pub signature: String,
    pub next: Option<Committee>,
    pub next_branch: Vec<String>,
    pub execution: ExecutionProof,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BootstrapFact {
    pub network: String,
    pub beacon: String,
    pub slot: u64,
    pub committee: String,
    pub execution: ExecutionFact,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct UpdateFact {
    pub network: String,
    pub committee: String,
    pub attested_slot: u64,
    pub signature_slot: u64,
    pub finalized_slot: u64,
    pub finalized_root: String,
    pub next_committee: Option<String>,
    pub execution: ExecutionFact,
}
impl Bootstrap {
    pub fn check(&self) -> Result<BootstrapFact> {
        self.network.validate()?;
        let layout = self.network.fork(self.header.slot)?.layout;
        let committee = self.committee.root()?;
        branch(
            committee,
            &self.committee_branch,
            layout.current_committee(),
            bytes(&self.header.state_root)?,
        )?;
        Ok(BootstrapFact {
            network: self.network.root(),
            beacon: hex(self.header.root()?),
            slot: self.header.slot,
            committee: hex(committee),
            execution: self.execution.check(&self.header, layout)?,
        })
    }
}
impl Update {
    #[cfg(feature = "bls")]
    pub fn check(&self) -> Result<UpdateFact> {
        use blst::{min_pk::*, BLST_ERROR};
        self.network.validate()?;
        ensure(
            self.signature_slot > self.attested.slot
                && self.attested.slot >= self.finalized.slot
                && self.finalized.slot > 0,
            "Update slot order",
        )?;
        // Three slots, and each is read by the fork of its own: the
        // branches are under the ATTESTED header's state, the execution
        // proof is under the FINALIZED header's body, and the signature's
        // domain is of the slot before the signature's (`signing_root`).
        // Across a fork they differ.
        let attested = self.network.fork(self.attested.slot)?.layout;
        let finalized = self.network.fork(self.finalized.slot)?.layout;
        let committee = self.committee.root()?;
        let bits = bytes::<64>(&self.bits)?;
        let count = bits.iter().map(|b| b.count_ones()).sum::<u32>();
        ensure(count >= 342, "Sync committee lacks supermajority")?;
        branch(
            self.finalized.root()?,
            &self.finality_branch,
            attested.finalized_root(),
            bytes(&self.attested.state_root)?,
        )?;
        let next = if let Some(next) = &self.next {
            let root = next.root()?;
            branch(
                root,
                &self.next_branch,
                attested.next_committee(),
                bytes(&self.attested.state_root)?,
            )?;
            Some(hex(root))
        } else {
            ensure(
                self.next_branch.is_empty(),
                "Unexpected next committee branch",
            )?;
            None
        };
        let public = self
            .committee
            .pubkeys
            .iter()
            .enumerate()
            .filter(|(i, _)| bits[i / 8] & (1 << (i % 8)) != 0)
            .map(|(_, p)| {
                PublicKey::key_validate(&bytes::<48>(p)?)
                    .map_err(|e| format!("Invalid BLS key: {e:?}"))
            })
            .collect::<Result<Vec<_>>>()?;
        let sig = Signature::sig_validate(&bytes::<96>(&self.signature)?, true)
            .map_err(|e| format!("Invalid BLS signature: {e:?}"))?;
        let aggregate = AggregatePublicKey::aggregate(&public.iter().collect::<Vec<_>>(), false)
            .map_err(|e| format!("BLS aggregate public key: {e:?}"))?
            .to_public_key();
        let public_affine: &blst::blst_p1_affine = (&aggregate).into();
        let signature_affine: &blst::blst_p2_affine = (&sig).into();
        // Use the synchronous pairing API. blst's std aggregate_verify wrapper
        // introduces mpsc/sched_yield even with no-threads; objective/proof WASM
        // has no thread scheduler. Parallelism belongs between independent proofs.
        let mut pairing = blst::Pairing::new(true, b"BLS_SIG_BLS12381G2_XMD:SHA-256_SSWU_RO_POP_");
        ensure(
            pairing.aggregate(
                public_affine,
                true,
                signature_affine,
                true,
                &self
                    .network
                    .signing_root(&self.attested, self.signature_slot)?,
                &[],
            ) == BLST_ERROR::BLST_SUCCESS,
            "Invalid Ethereum BLS signature",
        )?;
        pairing.commit();
        ensure(pairing.finalverify(None), "Invalid Ethereum BLS signature")?;
        Ok(UpdateFact {
            network: self.network.root(),
            committee: hex(committee),
            attested_slot: self.attested.slot,
            signature_slot: self.signature_slot,
            finalized_slot: self.finalized.slot,
            finalized_root: hex(self.finalized.root()?),
            next_committee: next,
            execution: self.execution.check(&self.finalized, finalized)?,
        })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "fact", deny_unknown_fields)]
pub enum Fact {
    Bootstrap(BootstrapFact),
    Update(UpdateFact),
    Header(ExecutionFact),
    Receipt(ReceiptFact),
    Account(AccountFact),
}
impl Fact {
    pub fn commitment(&self) -> Hash {
        let mut d = b"psibase.ethereum.evidence.v1\0".to_vec();
        d.extend_from_slice(&serde_json::to_vec(self).unwrap());
        hash(&d)
    }
}
mod execution;
pub use execution::*;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", content = "witness", deny_unknown_fields)]
pub enum Witness {
    Bootstrap(Bootstrap),
    Update(Update),
    Header(String),
    Receipt(ReceiptProof),
    Account(AccountProof),
}
impl Witness {
    #[cfg(feature = "bls")]
    pub fn check(&self) -> Result<Fact> {
        match self {
            Self::Bootstrap(w) => Ok(Fact::Bootstrap(w.check()?)),
            Self::Update(w) => Ok(Fact::Update(w.check()?)),
            Self::Header(w) => Ok(Fact::Header(execution_header(w)?)),
            Self::Receipt(w) => Ok(Fact::Receipt(w.check()?)),
            Self::Account(w) => Ok(Fact::Account(w.check()?)),
        }
    }
}
#[cfg(all(test, feature = "bls"))]
mod tests {
    use super::*;
    fn fixture() -> serde_json::Value {
        serde_json::from_str(include_str!("../fixtures/relay-fixture.json")).unwrap()
    }
    #[test]
    fn authenticated_evm_and_beacon_facts() {
        let f = fixture();
        for (_, proof) in f["proofs"].as_object().unwrap() {
            let w: Witness = serde_json::from_value(proof["witness"].clone()).unwrap();
            let fact = w.check().unwrap();
            assert_eq!(serde_json::to_value(&fact).unwrap(), proof["fact"]);
            assert_eq!(hex(fact.commitment()), proof["claim"]);
        }
    }
    /// Each block of the test chain is the keccak-256 of its header; the
    /// test beacon chain's finality is of that very header; each block
    /// names the one before; and each proof is under its block's root.
    #[test]
    fn each_test_block_is_its_headers_hash_and_each_proof_is_under_its_roots() {
        let f = fixture();
        let mut parent = None;
        for (name, finality) in [
            ("config", "bootstrap"),
            ("deposit", "deposit_update"),
            ("completed", "completed_update"),
        ] {
            let block = &f["evm"][name]["block"];
            let header = Witness::Header(block["header"].as_str().unwrap().into());
            let Fact::Header(header) = header.check().unwrap() else {
                panic!()
            };
            let header = serde_json::to_value(&header).unwrap();
            assert_eq!(
                header,
                serde_json::json!({
                    "block_hash": block["hash"],
                    "parent_hash": block["parent_hash"],
                    "state_root": block["state_root"],
                    "receipts_root": block["receipts_root"],
                    "block_number": block["number"],
                })
            );
            assert_eq!(f["proofs"][finality]["fact"]["fact"]["execution"], header);
            assert_eq!(
                f["proofs"][name]["fact"]["fact"]["receipts_root"],
                header["receipts_root"]
            );
            if let Some(parent) = parent {
                assert_eq!(header["parent_hash"], parent);
            }
            parent = Some(header["block_hash"].clone());
        }
        assert_eq!(
            f["proofs"]["account"]["fact"]["fact"]["state_root"],
            f["evm"]["config"]["block"]["state_root"]
        );
    }
    /// THE SECOND TEST NETWORK, whose schedule has a Gloas fork at slot
    /// 9024: each of its proofs is checked in the form of the forks of its
    /// slots, and says what was recorded.
    #[test]
    fn the_gloas_test_chain_is_checked_before_across_and_after_its_fork() {
        let f = fixture();
        let g = &f["gloas"];
        let network: Network = serde_json::from_value(g["network"].clone()).unwrap();
        assert_eq!(
            (network.forks[1].layout, network.forks[1].epoch * 32),
            (Layout::Gloas, 9024)
        );
        for (name, proof) in g["proofs"].as_object().unwrap() {
            let w: Witness = serde_json::from_value(proof["witness"].clone()).unwrap();
            let fact = w.check().unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(
                serde_json::to_value(&fact).unwrap(),
                proof["fact"],
                "{name}"
            );
            assert_eq!(hex(fact.commitment()), proof["claim"], "{name}");
        }
        // The form each one's execution proof has, and the lengths of its
        // branches (finality, next committee or the checkpoint's
        // committee, execution).
        let shape = |name: &str| {
            let w = &g["proofs"][name]["witness"]["witness"];
            let length = |member: &str| w[member].as_array().map_or(0, Vec::len);
            (
                w["execution"].get("header").is_some(),
                length("finality_branch"),
                length("next_branch") + length("committee_branch"),
                w["execution"]["branch"].as_array().unwrap().len(),
            )
        };
        assert_eq!(shape("bootstrap"), (false, 0, 6, 4));
        assert_eq!(shape("signed_across"), (false, 7, 0, 4));
        assert_eq!(shape("finalized_before"), (false, 9, 11, 4));
        assert_eq!(shape("bootstrap_after"), (true, 0, 11, 11));
        assert_eq!(shape("after"), (true, 9, 0, 11));
        // `signed_across` is attested before the fork and signed after it.
        let across = &g["proofs"]["signed_across"]["fact"]["fact"];
        assert!(across["attested_slot"].as_u64().unwrap() < 9024);
        assert!(across["signature_slot"].as_u64().unwrap() > 9024);
        // What each says of the execution chain: the blocks of the first
        // network's proofs, then the two made-up ones, each naming the one
        // before.
        let execution = |name: &str| g["proofs"][name]["fact"]["fact"]["execution"].clone();
        let block = |b: &serde_json::Value| {
            serde_json::json!({
                "block_hash": b["hash"],
                "parent_hash": b["parent_hash"],
                "state_root": b["state_root"],
                "receipts_root": b["receipts_root"],
                "block_number": b["number"],
            })
        };
        assert_eq!(execution("bootstrap"), block(&f["evm"]["config"]["block"]));
        assert_eq!(
            execution("signed_across"),
            block(&f["evm"]["deposit"]["block"])
        );
        assert_eq!(
            execution("finalized_before"),
            block(&f["evm"]["completed"]["block"])
        );
        assert_eq!(
            execution("bootstrap_after"),
            block(&f["evm"]["completed"]["block"])
        );
        assert_eq!(execution("after"), block(&g["blocks"]["five"]));
        assert_eq!(
            g["proofs"]["four"]["fact"]["fact"],
            block(&g["blocks"]["four"])
        );
        assert_eq!(
            g["blocks"]["five"]["parent_hash"],
            g["blocks"]["four"]["hash"]
        );
        assert_eq!(
            g["blocks"]["four"]["parent_hash"],
            f["evm"]["completed"]["block"]["hash"]
        );
        // The first network's proofs are of another network: the schedule
        // is part of what a fact names.
        assert_ne!(
            g["proofs"]["bootstrap"]["fact"]["fact"]["network"],
            f["proofs"]["bootstrap"]["fact"]["fact"]["network"]
        );
    }
    /// A header of `members` members: empty ones, but for the four that
    /// are read (parent, state root, receipts root, number).
    fn header_of(members: usize) -> String {
        let mut body = vec![];
        for index in 0..members {
            match index {
                0 | 3 | 5 => {
                    body.push(0xa0);
                    body.extend_from_slice(&[index as u8 + 1; 32]);
                }
                8 => body.push(7),
                _ => body.push(0x80),
            }
        }
        let mut encoded = if body.len() < 56 {
            vec![0xc0 + body.len() as u8]
        } else {
            vec![0xf8, body.len() as u8]
        };
        encoded.extend_from_slice(&body);
        hex(encoded)
    }
    /// AN EXECUTION HEADER HAS THE MEMBERS OF A FORK: 23 from the fork that
    /// comes with Gloas, and never 18, 19 or 22. Whatever their number,
    /// the four that are read are where they were.
    ///
    /// The fault this catches: a count let through that no fork has (a
    /// header cut short or grown still hashes to SOME hash, and `backfill`
    /// would take a header that is no block's), and a member read from
    /// another place once the header grew.
    #[test]
    fn an_execution_header_has_the_members_of_a_fork() {
        for members in 0..=32 {
            let read = execution_header(&header_of(members));
            if [15, 16, 17, 20, 21, 23].contains(&members) {
                let read = read.unwrap_or_else(|e| panic!("{members}: {e}"));
                assert_eq!(
                    (read.parent_hash, read.state_root, read.receipts_root),
                    (hex([1; 32]), hex([4; 32]), hex([6; 32])),
                    "{members}"
                );
                assert_eq!(read.block_number, 7);
            } else {
                assert_eq!(
                    read.unwrap_err(),
                    "Unsupported execution header layout",
                    "{members}"
                );
            }
        }
    }
    /// A SCHEDULE WRITTEN BEFORE GLOAS IS WHAT IT WAS: it reads, it is
    /// written and it hashes as before, so the relays that hold one and the
    /// facts that name one are untouched. A Gloas fork says `gloas` beside
    /// `electra`, and nothing else is a fork.
    #[test]
    fn a_fork_is_written_as_before_and_a_gloas_fork_says_so() {
        let old = r#"{"genesis_root":"4b363db94e286120d76eb905340fdd4e54bfe9f06bf33ff6cf5ad27f511bfe95","genesis_time":1606824023,"forks":[{"epoch":269568,"version":"04000000","electra":false},{"epoch":364032,"version":"05000000","electra":true},{"epoch":411392,"version":"06000000","electra":true}]}"#;
        let network: Network = serde_json::from_str(old).unwrap();
        network.validate().unwrap();
        assert_eq!(serde_json::to_string(&network).unwrap(), old);
        assert_eq!(
            network.forks.iter().map(|f| f.layout).collect::<Vec<_>>(),
            [Layout::Deneb, Layout::Electra, Layout::Electra]
        );
        // (It is the saved mainnet evidence's, and the network that
        // evidence's fact names is the hash of that very text.)
        let saved = include_str!("../fixtures/mainnet-bootstrap.json");
        assert!(saved.contains(old));
        let Fact::Bootstrap(fact) = serde_json::from_str::<Witness>(saved)
            .unwrap()
            .check()
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(fact.network, hex(hash(old.as_bytes())));
        assert_eq!(fact.network, network.root());

        let fork = |text: &str| serde_json::from_str::<Fork>(text);
        let gloas = r#"{"epoch":9,"version":"07000000","electra":true,"gloas":true}"#;
        assert_eq!(fork(gloas).unwrap().layout, Layout::Gloas);
        assert_eq!(serde_json::to_string(&fork(gloas).unwrap()).unwrap(), gloas);
        // (`gloas: false` is read, and is not written: one way to write a fork.)
        let electra = fork(r#"{"epoch":9,"version":"07000000","electra":true,"gloas":false}"#);
        assert_eq!(
            serde_json::to_string(&electra.unwrap()).unwrap(),
            r#"{"epoch":9,"version":"07000000","electra":true}"#
        );
        assert!(fork(r#"{"epoch":9,"version":"07000000","electra":false,"gloas":true}"#).is_err());
        assert!(fork(r#"{"epoch":9,"version":"07000000","gloas":true}"#).is_err());
        assert!(
            fork(r#"{"epoch":9,"version":"07000000","electra":true,"layout":"gloas"}"#).is_err()
        );

        // A schedule does not go back to an earlier layout.
        let mut back = network.clone();
        back.forks[2].layout = Layout::Deneb;
        assert_eq!(back.validate().unwrap_err(), "Fork schedule order");
        let mut on = network.clone();
        on.forks.push(
            fork(r#"{"epoch":505600,"version":"07000000","electra":true,"gloas":true}"#).unwrap(),
        );
        on.validate().unwrap();
        assert_ne!(on.root(), network.root());
        assert_eq!(on.fork(505600 * 32 - 1).unwrap().layout, Layout::Electra);
        assert_eq!(on.fork(505600 * 32).unwrap().layout, Layout::Gloas);
    }
    /// ONLY THE FORKS STILL AHEAD ARE SET (`with_forks_ahead`). A fork has
    /// begun at its first slot, where `fork` begins to answer it; from that
    /// slot on it cannot be set, changed or taken back, and one slot before
    /// it can.
    ///
    /// The faults this catches: the boundary one slot (or one epoch) off
    /// either way; a fork that has begun dropped or rewritten by the list
    /// given; the genesis root or time taken from anywhere but the schedule
    /// itself; a result `validate` refuses being returned.
    #[test]
    fn only_the_forks_ahead_of_a_slot_are_set() {
        let electra = Fork::new(0, [5, 0, 0, 0], Layout::Electra);
        let fulu = Fork::new(100, [6, 0, 0, 0], Layout::Electra);
        let gloas = Fork::new(282, [7, 0, 0, 0], Layout::Gloas);
        // (A fork made of its bytes is the fork its text reads as.)
        assert_eq!(
            gloas,
            serde_json::from_str::<Fork>(
                r#"{"epoch":282,"version":"07000000","electra":true,"gloas":true}"#
            )
            .unwrap()
        );
        let network = Network {
            genesis_root: hex([1; 32]),
            genesis_time: 1_700_000_000,
            forks: vec![electra.clone(), fulu.clone(), gloas.clone()],
        };
        let begins = 282 * 32;
        // The count of forks begun, said true: two before the Gloas fork's
        // first slot, three from it on.
        let begun = |slot: u64| if slot < begins { 2 } else { 3 };
        let forks = |slot: u64, ahead: &[&Fork]| {
            network
                .with_forks_ahead(
                    slot,
                    begun(slot),
                    ahead.iter().map(|f| (*f).clone()).collect(),
                )
                .map(|n| {
                    assert_eq!(
                        (&n.genesis_root, n.genesis_time),
                        (&network.genesis_root, network.genesis_time)
                    );
                    n.validate().unwrap();
                    n.forks
                })
        };

        // ONE SLOT BEFORE IT BEGINS the Gloas fork is ahead: it is changed
        // (another epoch, another version), taken back, or said again; the
        // two that have begun stay as they are.
        let later = Fork::new(300, [7, 0, 0, 1], Layout::Gloas);
        assert_eq!(
            forks(begins - 1, &[&later]).unwrap(),
            [electra.clone(), fulu.clone(), later.clone()]
        );
        assert_eq!(
            forks(begins - 1, &[]).unwrap(),
            [electra.clone(), fulu.clone()]
        );
        assert_eq!(forks(begins - 1, &[&gloas]).unwrap(), network.forks);
        // A fork of the very next epoch is ahead. One of this epoch is not:
        // it has begun, at the epoch's first slot as at its last.
        let next = Fork::new(282, [9, 0, 0, 0], Layout::Electra);
        assert_eq!(
            forks(begins - 1, &[&next, &later]).unwrap(),
            [electra.clone(), fulu.clone(), next.clone(), later.clone()]
        );
        let this = Fork::new(281, [9, 0, 0, 0], Layout::Electra);
        for slot in [281 * 32, begins - 1] {
            assert_eq!(
                forks(slot, &[&this]).unwrap_err(),
                "A fork that has begun cannot be set"
            );
        }

        // AT ITS FIRST SLOT, AND AFTER, it has begun: it stays, whatever the
        // list says, and the list may not name it or an earlier epoch.
        for slot in [begins, begins + 1, begins + 31, begins + 32] {
            assert_eq!(forks(slot, &[]).unwrap(), network.forks, "{slot}");
            for named in [&gloas, &later, &fulu] {
                let refused = named.epoch <= slot / 32;
                assert_eq!(
                    forks(slot, &[named]).is_err(),
                    refused,
                    "{slot} {}",
                    named.epoch
                );
            }
        }
        assert_eq!(
            forks(begins, &[&gloas]).unwrap_err(),
            "A fork that has begun cannot be set"
        );
        // (`later`, of epoch 300, is ahead of all four slots: it follows
        // the three that have begun.)
        assert_eq!(
            forks(begins, &[&later]).unwrap(),
            [electra.clone(), fulu.clone(), gloas.clone(), later.clone()]
        );

        // THE CALLER SAYS HOW MANY HAVE BEGUN, and is refused when the
        // schedule counts otherwise: whoever is one slot late (it holds two
        // to have begun, and the Gloas fork began at this slot) is not
        // answered as if its list had taken the fork back or put it later,
        // and whoever is one slot early is not either. Whatever the list.
        for ahead in [vec![], vec![later.clone()], vec![gloas.clone()]] {
            assert_eq!(
                network
                    .with_forks_ahead(begins, 2, ahead.clone())
                    .unwrap_err(),
                "Forks that have begun: 3, not 2"
            );
            assert_eq!(
                network
                    .with_forks_ahead(begins - 1, 3, ahead.clone())
                    .unwrap_err(),
                "Forks that have begun: 2, not 3"
            );
            assert_eq!(
                network.with_forks_ahead(begins - 1, 0, ahead).unwrap_err(),
                "Forks that have begun: 2, not 0"
            );
        }

        // The whole schedule is held to `validate`: the list in its order,
        // a layout that does not go back from the last fork that has begun,
        // and sixteen forks at most.
        let back = Fork::new(400, [8, 0, 0, 0], Layout::Electra);
        assert_eq!(
            forks(begins, &[&back]).unwrap_err(),
            "Fork schedule order",
            "Electra's layout after Gloas has begun"
        );
        forks(begins - 1, &[&back]).unwrap();
        assert_eq!(
            forks(begins - 1, &[&later, &gloas]).unwrap_err(),
            "Fork schedule order"
        );
        assert_eq!(
            forks(begins - 1, &[&later, &later]).unwrap_err(),
            "Fork schedule order"
        );
        let many = |count: u64| -> Vec<Fork> {
            (0..count)
                .map(|i| Fork::new(1000 + i, [10, 0, 0, 0], Layout::Gloas))
                .collect()
        };
        // (Two have begun at slot 9000: fourteen more make sixteen.)
        assert_eq!(
            network
                .with_forks_ahead(9000, 2, many(14))
                .unwrap()
                .forks
                .len(),
            16
        );
        assert_eq!(
            network.with_forks_ahead(9000, 2, many(15)).unwrap_err(),
            "Fork schedule limit"
        );
        // A SCHEDULE OF NO FORK is none. (Before the first fork's epoch
        // nothing has begun, and a list that names nothing leaves nothing.)
        let unborn = Network {
            genesis_root: hex([1; 32]),
            genesis_time: 1_700_000_000,
            forks: vec![fulu.clone()],
        };
        assert_eq!(
            unborn.with_forks_ahead(31, 0, vec![]).unwrap_err(),
            "Fork schedule limit"
        );
        assert_eq!(
            unborn
                .with_forks_ahead(31, 0, vec![gloas.clone()])
                .unwrap()
                .forks,
            [gloas.clone()]
        );
    }
    /// A SCHEDULE WRITES A VALUE ONE WAY. Its hash is over its text, so a
    /// genesis root or a version written another way (a prefix, a capital
    /// letter, a byte short) is no schedule: `init`, the result of
    /// `setForks` and a relayer reading its file all refuse it, in place of
    /// keeping the same network under another hash.
    #[test]
    fn a_schedule_writes_its_hex_one_way() {
        let network = |root: String, version: &str| Network {
            genesis_root: root,
            genesis_time: 1_700_000_000,
            forks: vec![Fork {
                epoch: 0,
                version: version.into(),
                layout: Layout::Electra,
            }],
        };
        let root = hex([0xab; 32]);
        network(root.clone(), "0700000a").validate().unwrap();
        assert_eq!(
            network(root.clone(), "0700000a").forks[0],
            Fork::new(0, [7, 0, 0, 10], Layout::Electra)
        );
        for version in [
            "0x0700000a",
            "0700000A",
            "0700000",
            "0700000a0",
            " 700000a",
            "",
        ] {
            assert_eq!(
                network(root.clone(), version).validate().unwrap_err(),
                "Fork schedule hex form",
                "{version}"
            );
        }
        for other in [
            format!("0x{root}"),
            root.to_uppercase(),
            root[2..].to_string(),
            format!("{root}00"),
        ] {
            assert_eq!(
                network(other.clone(), "0700000a").validate().unwrap_err(),
                "Fork schedule hex form",
                "{other}"
            );
        }
        // (The forms that are refused are bytes all the same: it is the
        // text that is held to one form.)
        assert_eq!(bytes::<4>("0x0700000A").unwrap(), [7, 0, 0, 10]);
    }
    /// The execution part of a witness is one form or the other, written
    /// as the form itself: the one before Gloas as it always was.
    #[test]
    fn an_execution_proof_is_one_form_or_the_other() {
        let read = |text: &str| serde_json::from_str::<ExecutionProof>(text);
        let payload = r#"{"fields":["00"],"branch":["11"]}"#;
        let built_on = r#"{"header":"c0","branch":["11"]}"#;
        assert!(matches!(read(payload).unwrap(), ExecutionProof::Payload(_)));
        assert!(matches!(
            read(built_on).unwrap(),
            ExecutionProof::BuiltOn(_)
        ));
        assert_eq!(
            serde_json::to_string(&read(payload).unwrap()).unwrap(),
            payload
        );
        assert_eq!(
            serde_json::to_string(&read(built_on).unwrap()).unwrap(),
            built_on
        );
        assert!(read(r#"{"fields":["00"],"header":"c0","branch":[]}"#).is_err());
        assert!(read(r#"{"branch":[]}"#).is_err());
        assert!(read(r#"{"header":"c0"}"#).is_err());
        assert!(read(r#"{"header":"c0","branch":[],"hash":"00"}"#).is_err());
        // (What the first network's proofs hold is read and written back unchanged.)
        let f = fixture();
        let kept = &f["proofs"]["bootstrap"]["witness"];
        let w: Witness = serde_json::from_value(kept.clone()).unwrap();
        assert_eq!(&serde_json::to_value(&w).unwrap(), kept);
    }
    #[test]
    fn altered_roots_paths_receipts_and_domains_are_rejected() {
        let f = fixture();
        let original: Witness =
            serde_json::from_value(f["proofs"]["deposit_update"]["witness"].clone()).unwrap();
        let Witness::Update(mut u) = original else {
            panic!()
        };
        u.finality_branch[0] = "ff".repeat(32);
        assert!(u.check().is_err());
        let Witness::Update(mut u) =
            serde_json::from_value(f["proofs"]["deposit_update"]["witness"].clone()).unwrap()
        else {
            panic!()
        };
        u.bits = "01".repeat(64);
        assert!(u.check().is_err());
        let Witness::Update(mut u) =
            serde_json::from_value(f["proofs"]["deposit_update"]["witness"].clone()).unwrap()
        else {
            panic!()
        };
        u.network.genesis_root = "aa".repeat(32);
        assert!(u.check().is_err());
        let Witness::Update(mut u) =
            serde_json::from_value(f["proofs"]["deposit_update"]["witness"].clone()).unwrap()
        else {
            panic!()
        };
        let ExecutionProof::Payload(payload) = &mut u.execution else {
            panic!()
        };
        payload.fields[3] = "aa".repeat(32);
        assert!(u.check().is_err());
        let Witness::Receipt(mut r) =
            serde_json::from_value(f["proofs"]["deposit"]["witness"].clone()).unwrap()
        else {
            panic!()
        };
        r.receipts_root = "ff".repeat(32);
        assert!(r.check().is_err());
        let Witness::Account(mut a) =
            serde_json::from_value(f["proofs"]["account"]["witness"].clone()).unwrap()
        else {
            panic!()
        };
        a.nodes.push(a.nodes[0].clone());
        assert!(a.check().is_err());
    }
}
#[cfg(all(test, feature = "bls"))]
mod mainnet_tests {
    use super::*;
    #[test]
    fn saved_mainnet_fulu_bls_and_execution_roots() {
        let bootstrap: Witness =
            serde_json::from_str(include_str!("../fixtures/mainnet-bootstrap.json")).unwrap();
        let update: Witness =
            serde_json::from_str(include_str!("../fixtures/mainnet-finality.json")).unwrap();
        let Fact::Bootstrap(b) = bootstrap.check().unwrap() else {
            panic!()
        };
        let Fact::Update(u) = update.check().unwrap() else {
            panic!()
        };
        assert_eq!(b.network, u.network);
        assert_eq!(b.committee, u.committee);
        assert_eq!(b.beacon, u.finalized_root);
        assert_eq!(b.execution, u.execution);
    }
}
/// SEPOLIA, ON BOTH SIDES OF ITS GLOAS FORK (epoch 353,024, slot
/// 11,296,768, the first slot of sync-committee period 1379), as its
/// public nodes answered on 2026-12-21 and as the relayer made witnesses
/// of the answers (`eth-relayer bootstrap`, `update`):
///
/// - `sepolia-before.json`: the update of period 1378, the last before
///   the fork. Fulu's form, and Fulu's version in the domain.
/// - `sepolia-after.json`: the update of period 1379, the first after
///   it. Gloas's form, and Gloas's version in the domain. It is signed by
///   the committee the one before names as next.
/// - `sepolia-bootstrap.json`: the checkpoint of slot 11,843,168.
///
/// The signatures are those of Sepolia's sync committees and are checked.
#[cfg(all(test, feature = "bls"))]
mod sepolia_tests {
    use super::*;
    fn update(saved: &str) -> Update {
        let Witness::Update(u) = serde_json::from_str(saved).unwrap() else {
            panic!()
        };
        u
    }
    fn before() -> Update {
        update(include_str!("../fixtures/sepolia-before.json"))
    }
    fn after() -> Update {
        update(include_str!("../fixtures/sepolia-after.json"))
    }
    fn bootstrap() -> Bootstrap {
        let saved = include_str!("../fixtures/sepolia-bootstrap.json");
        let Witness::Bootstrap(b) = serde_json::from_str(saved).unwrap() else {
            panic!()
        };
        b
    }
    const FORK: u64 = 353_024 * 32;

    /// ONE SCHEDULE READS BOTH SIDES OF THE FORK, each in its own form and
    /// with its own version in the signature's domain, and the committee
    /// that signs after the fork is the one named before it.
    ///
    /// The faults this catches: Gloas's places in the beacon state and the
    /// block body (735, 2946, 2856) being any others; the header built on
    /// not being read where a header of 23 members has its facts; the
    /// domain taking the version of the wrong side of the fork.
    #[test]
    fn saved_sepolia_updates_before_and_after_the_gloas_fork() {
        let (before, after) = (before(), after());
        assert_eq!(before.network, after.network);
        assert_eq!(
            before
                .network
                .forks
                .iter()
                .map(|f| (f.version.as_str(), f.layout))
                .collect::<Vec<_>>(),
            [
                ("90000073", Layout::Deneb),
                ("90000074", Layout::Electra),
                ("90000075", Layout::Electra),
                ("90000076", Layout::Gloas),
            ]
        );
        assert_eq!(before.network.forks[3].epoch * 32, FORK);
        assert!(before.signature_slot < FORK && FORK < after.finalized.slot);
        assert_eq!(FORK / PERIOD, after.signature_slot / PERIOD);
        assert!(matches!(before.execution, ExecutionProof::Payload(_)));
        assert!(matches!(after.execution, ExecutionProof::BuiltOn(_)));
        assert_eq!(
            (before.finality_branch.len(), before.next_branch.len()),
            (7, 6)
        );
        assert_eq!(
            (after.finality_branch.len(), after.next_branch.len()),
            (9, 11)
        );
        for witness in [&before, &after] {
            let size = serde_json::to_vec(&Witness::Update(witness.clone()))
                .unwrap()
                .len();
            assert!(size <= MAX_WITNESS, "{size}");
        }
        let b = before.check().unwrap();
        let a = after.check().unwrap();
        assert_eq!(a.network, b.network);
        assert_eq!(Some(&a.committee), b.next_committee.as_ref());
        assert!(a.next_committee.is_some() && a.next_committee != b.next_committee);
        assert_eq!(
            (b.finalized_slot, a.finalized_slot),
            (11_290_112, 11_297_184)
        );
        // The execution blocks: the finalized block's own payload before
        // the fork; after it, the block the finalized block builds on,
        // read from its header of 23 members.
        assert_eq!(b.execution.block_number, 11_849_735);
        assert_eq!(a.execution.block_number, 11_856_686);
        assert_eq!(
            a.execution.block_hash,
            "9a8acc058dffdb10c5a143b937608aff8eb8d61ae94771a95b319529dbe7543d"
        );
        let ExecutionProof::BuiltOn(built_on) = &after.execution else {
            panic!()
        };
        assert_eq!(execution_header(&built_on.header).unwrap(), a.execution);
    }
    /// THE CHECKPOINT AFTER THE FORK: the committee is under the state at
    /// Gloas's place (2945), and the block is the one the checkpoint's
    /// beacon block builds on.
    #[test]
    fn saved_sepolia_gloas_checkpoint() {
        let b = bootstrap();
        assert!(b.header.slot > FORK);
        assert_eq!(b.committee_branch.len(), 11);
        let fact = b.check().unwrap();
        assert_eq!(fact.slot, 11_843_168);
        assert_eq!(fact.network, after().check().unwrap().network);
        assert_eq!(fact.execution.block_number, 12_382_586);
        assert_eq!(
            fact.execution.block_hash,
            "f0ec65113bd755dd9b78d37406a78ab7cf0af0b4db26045e6a62d1046e1eb012"
        );
    }
    fn refused<T: std::fmt::Debug>(checked: Result<T>, why: &str) {
        assert_eq!(checked.unwrap_err(), why);
    }
    /// GLOAS'S PROOFS ARE NOT READ AT THE OLD PLACES, NOR THE OLD ONES AT
    /// GLOAS'S: with a schedule that gives a slot the layout of the other
    /// side of the fork, every real proof is refused, and for its length
    /// (no branch of one layout is as long as the other's).
    #[test]
    fn a_proof_is_not_read_at_the_places_of_another_fork() {
        // Sepolia's schedule with its Gloas fork read as one more fork of
        // Electra's layout: the same versions, so the signature is right.
        let mut u = after();
        u.network.forks[3].layout = Layout::Electra;
        refused(u.check(), "Merkle branch length");
        let mut b = bootstrap();
        b.network.forks[3].layout = Layout::Electra;
        refused(b.check(), "Merkle branch length");
        // And the reverse: Fulu's fork read as Gloas's.
        let mut u = before();
        u.network.forks[2].layout = Layout::Gloas;
        refused(u.check(), "Merkle branch length");
    }
    /// THE DOMAIN HAS THE VERSION OF THE SIGNATURE'S SIDE OF THE FORK, and
    /// of no other fork of the schedule.
    #[test]
    fn the_signature_is_under_the_version_of_its_side_of_the_fork() {
        // The version of the wrong side, on each side.
        let mut u = after();
        u.network.forks[3].version = "90000075".into();
        refused(u.check(), "Invalid Ethereum BLS signature");
        let mut u = before();
        u.network.forks[2].version = "90000076".into();
        refused(u.check(), "Invalid Ethereum BLS signature");
        // The versions of the forks a signature is NOT of are not read.
        let mut u = after();
        for fork in &mut u.network.forks[..3] {
            fork.version = "00000000".into();
        }
        u.check().unwrap();
        let mut u = before();
        u.network.forks[3].version = "00000000".into();
        u.check().unwrap();
    }
    /// THE FACTS ARE THOSE OF THE HEADER THAT HASHES TO THE PROVEN HASH,
    /// and of no other: another block's header (here the checkpoint's, a
    /// real header of the same form) under this update's branch, or this
    /// header with one byte of its state root changed, is refused.
    #[test]
    fn a_header_that_does_not_hash_to_the_proven_hash_is_refused() {
        let other = bootstrap();
        let ExecutionProof::BuiltOn(other) = other.execution else {
            panic!()
        };
        let mut u = after();
        let ExecutionProof::BuiltOn(proof) = &mut u.execution else {
            panic!()
        };
        let own = std::mem::replace(&mut proof.header, other.header.clone());
        execution_header(&other.header).unwrap();
        refused(u.check(), "Merkle branch mismatch");

        let ExecutionProof::BuiltOn(proof) = &mut u.execution else {
            panic!()
        };
        let state_root = execution_header(&own).unwrap().state_root;
        let mut changed = state_root.clone().into_bytes();
        changed[0] = if changed[0] == b'0' { b'1' } else { b'0' };
        proof.header = own.replace(&state_root, std::str::from_utf8(&changed).unwrap());
        assert_ne!(proof.header, own);
        assert_ne!(
            execution_header(&proof.header).unwrap().state_root,
            state_root
        );
        refused(u.check(), "Merkle branch mismatch");

        // (Put back, it is taken.)
        let ExecutionProof::BuiltOn(proof) = &mut u.execution else {
            panic!()
        };
        proof.header = own;
        u.check().unwrap();
    }
    /// EACH FORM ONLY ON ITS SIDE OF THE FORK, with real proofs: a real
    /// header built on, given for a slot before the fork, and a real
    /// payload header given for a slot after it, are refused for their
    /// form, before any branch is looked at.
    #[test]
    fn the_form_of_the_other_side_of_the_fork_is_refused() {
        let (mut b, mut a) = (before(), after());
        std::mem::swap(&mut b.execution, &mut a.execution);
        refused(
            b.check(),
            "Before Gloas the execution proof is the payload header",
        );
        refused(
            a.check(),
            "A Gloas slot has no execution payload header: prove the header it builds on",
        );
    }
}

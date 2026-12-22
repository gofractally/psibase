//! Witnesses made from what Ethereum's nodes answer: a beacon node's
//! light-client data (`/eth/v1/beacon/light_client/...`) and, from Gloas,
//! an execution node's block (`eth_getBlockByHash`).
//!
//! Nothing here asks a node: `main` does, and hands the answers over. What
//! is made here is in the form of the fork of each slot, by the relay's own
//! schedule (`Network`), as the validator will read it.
//!
//! FROM GLOAS a light-client header proves only the HASH of the execution
//! block its beacon block builds on. The relay keeps that block's parent,
//! roots and number, so the witness carries the block's header, and the
//! header comes from an execution node, which is believed in nothing:
//! `header_of` encodes the header from the node's answer, hashes it, and
//! refuses it unless that is the hash the beacon header proves.
use anyhow::{anyhow, bail, ensure, Context, Result};
use ethrelay_core::{
    bytes, hex, keccak, pair, tree, uint, Beacon, Bootstrap, BuiltOn, Committee, Execution,
    ExecutionProof, Hash, Layout, Network, Update, Witness, PERIOD,
};
use serde_json::Value;

fn member<'a>(v: &'a Value, name: &str) -> Result<&'a Value> {
    v.get(name)
        .filter(|m| !m.is_null())
        .ok_or_else(|| anyhow!("the answer has no `{name}`"))
}
fn text<'a>(v: &'a Value, name: &str) -> Result<&'a str> {
    member(v, name)?
        .as_str()
        .ok_or_else(|| anyhow!("`{name}` is not a text"))
}
/// Hex as the relay's witnesses write it: lower case, with no `0x`.
fn plain_of(v: &Value, name: &str) -> Result<String> {
    let s = v
        .as_str()
        .ok_or_else(|| anyhow!("`{name}` is not a text"))?;
    let s = s.strip_prefix("0x").unwrap_or(s);
    ensure!(
        s.len() % 2 == 0 && s.bytes().all(|b| b.is_ascii_hexdigit()),
        "`{name}` is not hex"
    );
    Ok(s.to_ascii_lowercase())
}
fn plain(v: &Value, name: &str) -> Result<String> {
    plain_of(member(v, name)?, name)
}
fn raw(v: &Value, name: &str) -> Result<Vec<u8>> {
    let s = plain(v, name)?;
    Ok((0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect())
}
fn fixed<const N: usize>(v: &Value, name: &str) -> Result<[u8; N]> {
    raw(v, name)?
        .try_into()
        .map_err(|_| anyhow!("`{name}` is not {N} bytes"))
}
/// A number as a beacon node writes one: decimal, in a text.
fn number(v: &Value, name: &str) -> Result<u64> {
    text(v, name)?
        .parse()
        .with_context(|| format!("`{name}` is not a number"))
}
fn list(v: &Value, name: &str) -> Result<Vec<String>> {
    let items = member(v, name)?
        .as_array()
        .ok_or_else(|| anyhow!("`{name}` is not a list"))?;
    ensure!(items.len() <= 512, "`{name}` is too long");
    items.iter().map(|item| plain_of(item, name)).collect()
}
fn beacon(header: &Value) -> Result<Beacon> {
    let v = member(header, "beacon")?;
    Ok(Beacon {
        slot: number(v, "slot")?,
        proposer_index: number(v, "proposer_index")?,
        parent_root: plain(v, "parent_root")?,
        state_root: plain(v, "state_root")?,
        body_root: plain(v, "body_root")?,
    })
}
fn committee(v: &Value, name: &str) -> Result<Committee> {
    let v = member(v, name)?;
    Ok(Committee {
        pubkeys: list(v, "pubkeys")?,
        aggregate_pubkey: plain(v, "aggregate_pubkey")?,
    })
}
/// What a beacon node answers a light-client request with: its `data`. (A
/// list of updates is a list of such answers: `main` takes one of them.)
pub fn data(answer: &Value) -> Result<&Value> {
    member(answer, "data").with_context(|| {
        let said: String = answer.to_string().chars().take(200).collect();
        format!("not a light-client answer: {said}")
    })
}

/// The hash (0x and 64 hex digits) of the execution block whose header
/// the witness of this light-client header carries: a Gloas header's
/// `execution_block_hash`. None for a header before Gloas, whose witness
/// is made of the answer alone.
pub fn built_on(network: &Network, header: &Value) -> Result<Option<String>> {
    let slot = beacon(header)?.slot;
    if network.fork(slot).map_err(|e| anyhow!(e))?.layout != Layout::Gloas {
        return Ok(None);
    }
    ensure!(
        header.get("execution_block_hash").is_some(),
        "the relay's schedule has slot {slot} in Gloas, and the beacon node answers its header \
         in an earlier form: the schedule and the node disagree about the fork"
    );
    let hash: Hash = fixed(header, "execution_block_hash")?;
    Ok(Some(format!("0x{}", hex(hash))))
}

fn rlp_head(base: u8, len: usize) -> Vec<u8> {
    if len < 56 {
        return vec![base + len as u8];
    }
    let be = len.to_be_bytes();
    let be = &be[be.iter().position(|b| *b != 0).unwrap()..];
    let mut out = vec![base + 55 + be.len() as u8];
    out.extend_from_slice(be);
    out
}
fn rlp_bytes(b: &[u8]) -> Vec<u8> {
    if b.len() == 1 && b[0] < 0x80 {
        return b.to_vec();
    }
    let mut out = rlp_head(0x80, b.len());
    out.extend_from_slice(b);
    out
}
/// An execution node's quantity (`0x` and hex digits, no leading zero) as
/// RLP writes an integer: its bytes with no leading zero byte.
fn quantity(block: &Value, name: &str) -> Result<Vec<u8>> {
    let s = text(block, name)?;
    let digits = s
        .strip_prefix("0x")
        .ok_or_else(|| anyhow!("`{name}` is not a quantity"))?;
    ensure!(
        !digits.is_empty() && digits.len() <= 64 && digits.bytes().all(|b| b.is_ascii_hexdigit()),
        "`{name}` is not a quantity"
    );
    let even = if digits.len() % 2 == 1 {
        format!("0{digits}")
    } else {
        digits.to_string()
    };
    let b: Vec<u8> = (0..even.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&even[i..i + 2], 16).unwrap())
        .collect();
    Ok(b[b.iter().position(|x| *x != 0).unwrap_or(b.len())..].to_vec())
}
/// The members of an execution header, in the header's order, as an
/// execution node names them, and whether each is a quantity. The first 15
/// are in every header; each fork since added to the end, and a header has
/// those of its fork and of the forks before: London (1), Shanghai (1),
/// Cancun (3), Prague (1), and the fork that comes with Gloas (2).
const HEADER: [(&str, bool); 23] = [
    ("parentHash", false),
    ("sha3Uncles", false),
    ("miner", false),
    ("stateRoot", false),
    ("transactionsRoot", false),
    ("receiptsRoot", false),
    ("logsBloom", false),
    ("difficulty", true),
    ("number", true),
    ("gasLimit", true),
    ("gasUsed", true),
    ("timestamp", true),
    ("extraData", false),
    ("mixHash", false),
    ("nonce", false),
    ("baseFeePerGas", true),
    ("withdrawalsRoot", false),
    ("blobGasUsed", true),
    ("excessBlobGas", true),
    ("parentBeaconBlockRoot", false),
    ("requestsHash", false),
    ("blockAccessListHash", false),
    ("slotNumber", true),
];
/// The header of `block` (what an execution node answers
/// `eth_getBlockByHash` with: its `result`), encoded as Ethereum hashes
/// it. A member the block does not have is left out, with all after it.
pub fn header_rlp(block: &Value) -> Result<Vec<u8>> {
    let mut members = vec![];
    for (index, (name, is_quantity)) in HEADER.iter().enumerate() {
        if block.get(name).map_or(true, Value::is_null) {
            ensure!(index >= 15, "the block has no `{name}`");
            break;
        }
        members.push(rlp_bytes(&if *is_quantity {
            quantity(block, name)?
        } else {
            raw(block, name)?
        }));
    }
    let body = members.concat();
    let mut out = rlp_head(0xc0, body.len());
    out.extend_from_slice(&body);
    Ok(out)
}
/// THE RELAYER'S OWN CHECK OF WHAT AN EXECUTION NODE ANSWERED: the header
/// of `block`, as the witness carries it, only if it hashes to `proven`,
/// the hash a beacon header proves. The node's own `hash` member is not
/// read: a node that answers another block, or this block with a member
/// altered, is refused here, before a witness is made of it.
pub fn header_of(block: &Value, proven: &str) -> Result<String> {
    let proven: Hash = bytes(proven).map_err(|e| anyhow!(e))?;
    let encoded = header_rlp(block)?;
    let hash = keccak(&encoded);
    ensure!(
        hash == proven,
        "the execution node's header does not hash to the hash the beacon header proves: it \
         hashes to {}, and {} is proven (another block, an altered member, or a header with a \
         member this relayer does not know)",
        hex(hash),
        hex(proven)
    );
    Ok(hex(encoded))
}

/// A decimal number of up to 256 bits as SSZ writes a uint256.
fn uint256(v: &Value, name: &str) -> Result<Hash> {
    let s = text(v, name)?;
    ensure!(
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()),
        "`{name}` is not a number"
    );
    let mut out = [0u8; 32];
    for digit in s.bytes() {
        let mut carry = u32::from(digit - b'0');
        for byte in out.iter_mut() {
            let n = u32::from(*byte) * 10 + carry;
            *byte = n as u8;
            carry = n >> 8;
        }
        ensure!(carry == 0, "`{name}` does not fit 256 bits");
    }
    Ok(out)
}
/// The execution part BEFORE Gloas: the 17 member roots of the payload
/// header a light-client header carries (`execution`), and its branch.
fn payload(header: &Value) -> Result<Execution> {
    let e = header.get("execution").ok_or_else(|| {
        anyhow!(
            "by the relay's schedule this light-client header's slot is before Gloas, and it \
             carries no payload header (`execution`). A beacon node answers so for a finalized \
             block before the fork in an update attested after it: the relay takes such a \
             block's payload header, which this answer does not hold. An update whose \
             finalized block is after the fork (two epochs later) can be made."
        )
    })?;
    let mut fee = [0u8; 32];
    fee[..20].copy_from_slice(&fixed::<20>(e, "fee_recipient")?);
    let bloom = fixed::<256>(e, "logs_bloom")?;
    let bloom = tree(bloom.chunks(32).map(|c| c.try_into().unwrap()).collect());
    let extra = raw(e, "extra_data")?;
    ensure!(extra.len() <= 32, "`extra_data` is longer than 32 bytes");
    let mut chunk = [0u8; 32];
    chunk[..extra.len()].copy_from_slice(&extra);
    let extra = pair(chunk, uint(extra.len() as u64));
    let fields: [Hash; 17] = [
        fixed(e, "parent_hash")?,
        fee,
        fixed(e, "state_root")?,
        fixed(e, "receipts_root")?,
        bloom,
        fixed(e, "prev_randao")?,
        uint(number(e, "block_number")?),
        uint(number(e, "gas_limit")?),
        uint(number(e, "gas_used")?),
        uint(number(e, "timestamp")?),
        extra,
        uint256(e, "base_fee_per_gas")?,
        fixed(e, "block_hash")?,
        fixed(e, "transactions_root")?,
        fixed(e, "withdrawals_root")?,
        uint(number(e, "blob_gas_used")?),
        uint(number(e, "excess_blob_gas")?),
    ];
    Ok(Execution {
        fields: fields.iter().map(hex).collect(),
        branch: list(header, "execution_branch")?,
    })
}
/// The execution part of the witness of a light-client header, in the
/// form of the fork of its slot. `block` is the execution block
/// `built_on` named, as an execution node answered it: needed from Gloas,
/// and checked (`header_of`).
fn execution(network: &Network, header: &Value, block: Option<&Value>) -> Result<ExecutionProof> {
    let Some(proven) = built_on(network, header)? else {
        return Ok(ExecutionProof::Payload(payload(header)?));
    };
    let block = block.ok_or_else(|| {
        anyhow!("a Gloas header needs the execution block {proven} from an execution node")
    })?;
    Ok(ExecutionProof::BuiltOn(BuiltOn {
        header: header_of(block, &proven)?,
        branch: list(header, "execution_branch")?,
    }))
}

/// The light-client header of a bootstrap's `data` whose execution block
/// the witness proves.
pub fn bootstrap_header(data: &Value) -> Result<&Value> {
    member(data, "header").context("not a light-client bootstrap")
}
/// The same of an update's `data`: its finalized header.
pub fn update_header(data: &Value) -> Result<&Value> {
    member(data, "finalized_header").context("not a light-client update")
}

/// The witness of a checkpoint, from a beacon node's
/// `light_client/bootstrap/<block root>` (`data`).
pub fn bootstrap(network: &Network, data: &Value, block: Option<&Value>) -> Result<Witness> {
    let header = bootstrap_header(data)?;
    Ok(Witness::Bootstrap(Bootstrap {
        network: network.clone(),
        header: beacon(header)?,
        committee: committee(data, "current_sync_committee")?,
        committee_branch: list(data, "current_sync_committee_branch")?,
        execution: execution(network, header, block)?,
    }))
}
/// The witness of finality, from a beacon node's
/// `light_client/finality_update` or one of its `light_client/updates`
/// (`data`), signed by `signing`: the committee of the signature's period.
pub fn update(
    network: &Network,
    signing: &Committee,
    data: &Value,
    block: Option<&Value>,
) -> Result<Witness> {
    let finalized = update_header(data)?;
    let attested = member(data, "attested_header").context("not a light-client update")?;
    let aggregate = member(data, "sync_aggregate").context("not a light-client update")?;
    let next = match data.get("next_sync_committee") {
        Some(_) => Some(committee(data, "next_sync_committee")?),
        None => None,
    };
    Ok(Witness::Update(Update {
        network: network.clone(),
        committee: signing.clone(),
        attested: beacon(attested)?,
        finalized: beacon(finalized)?,
        finality_branch: list(data, "finality_branch")?,
        signature_slot: number(data, "signature_slot")?,
        bits: plain(aggregate, "sync_committee_bits")?,
        signature: plain(aggregate, "sync_committee_signature")?,
        next_branch: match next {
            Some(_) => list(data, "next_sync_committee_branch")?,
            None => vec![],
        },
        next,
        execution: execution(network, finalized, block)?,
    }))
}
/// The slot an update's `data` was signed at: its period's committee signs.
pub fn signature_slot(data: &Value) -> Result<u64> {
    number(data, "signature_slot")
}
/// The committee that signs in `period`, out of a witness made earlier:
/// a checkpoint's own committee, an update's signing committee, or the
/// next committee an update names. (Whether it IS that period's committee
/// is the relay's to say, from what it holds: here it is only picked.)
pub fn committee_of(period: u64, earlier: &Witness) -> Result<Committee> {
    match earlier {
        Witness::Bootstrap(b) if b.header.slot / PERIOD == period => Ok(b.committee.clone()),
        Witness::Update(u) if u.signature_slot / PERIOD == period => Ok(u.committee.clone()),
        Witness::Update(u) if u.attested.slot / PERIOD + 1 == period && u.next.is_some() => {
            Ok(u.next.clone().unwrap())
        }
        _ => bail!("the earlier proof holds no committee of period {period}"),
    }
}

/// The evidence: what Sepolia's nodes answered on 2026-12-21 (`tests/data`:
/// a finality update and the execution block its finalized header builds
/// on, both after Sepolia's Gloas fork, and the update of the last period
/// before it), with the committees out of the witnesses core keeps
/// (`core/fixtures/sepolia-*.json`, which this program made). The
/// signatures are Sepolia's committees' and are checked.
#[cfg(test)]
mod tests {
    use super::*;
    use ethrelay_core::Fact;

    fn json(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }
    /// Sepolia's checkpoint of slot 11,843,168, after its Gloas fork: its
    /// network, and the committee of period 1445.
    fn checkpoint() -> Bootstrap {
        let saved = include_str!("../../../core/fixtures/sepolia-bootstrap.json");
        let Witness::Bootstrap(b) = serde_json::from_str(saved).unwrap() else {
            panic!()
        };
        b
    }
    /// `light_client/finality_update`, as answered: slot 11,843,168 is final.
    fn finality() -> Value {
        json(include_str!("../tests/data/sepolia-finality-11843168.json"))
    }
    /// `eth_getBlockByHash` of the block that slot builds on, 12,382,586,
    /// as answered (its lists of transactions and withdrawals emptied).
    fn block() -> Value {
        json(include_str!("../tests/data/sepolia-block-12382586.json"))["result"].take()
    }
    const BLOCK: &str = "0xf0ec65113bd755dd9b78d37406a78ab7cf0af0b4db26045e6a62d1046e1eb012";
    fn refusal(made: Result<Witness>) -> String {
        match made {
            Ok(_) => panic!("a witness was made"),
            Err(e) => format!("{e:#}"),
        }
    }

    /// FROM GLOAS the witness is the beacon node's answer and the header
    /// of the block it names, from an execution node: together they pass
    /// the validator's check, signature and all, and say what the
    /// checkpoint of the same slot says.
    #[test]
    fn a_gloas_update_is_made_of_the_beacon_answer_and_the_header_built_on() {
        let checkpoint = checkpoint();
        let answer = finality();
        let data = data(&answer).unwrap();
        let network = &checkpoint.network;
        assert_eq!(
            built_on(network, update_header(data).unwrap()).unwrap(),
            Some(BLOCK.to_string())
        );
        let signing = committee_of(
            signature_slot(data).unwrap() / PERIOD,
            &Witness::Bootstrap(checkpoint.clone()),
        )
        .unwrap();
        let made = update(network, &signing, data, Some(&block())).unwrap();
        assert!(serde_json::to_vec(&made).unwrap().len() <= ethrelay_core::MAX_WITNESS);
        let Witness::Update(u) = &made else { panic!() };
        let ExecutionProof::BuiltOn(proof) = &u.execution else {
            panic!("the form before Gloas")
        };
        assert_eq!(proof.branch.len(), 11);
        assert_eq!(u.finality_branch.len(), 9);
        let Fact::Update(fact) = made.check().unwrap() else {
            panic!()
        };
        let was = checkpoint.check().unwrap();
        assert_eq!(fact.finalized_root, was.beacon);
        assert_eq!(fact.execution, was.execution);
        assert_eq!(fact.execution.block_number, 12_382_586);
        assert_eq!(format!("0x{}", fact.execution.block_hash), BLOCK);
        assert_eq!((fact.network, fact.committee), (was.network, was.committee));
    }

    /// THE RELAYER SENDS NO HEADER IT DID NOT HASH ITSELF. An execution
    /// node is believed in nothing: its block with one member altered and
    /// its `hash` member left saying the proven hash, another block, or a
    /// block with a member missing, is refused before a witness is made.
    ///
    /// The fault this catches: the node's `hash` member compared with the
    /// proven hash in place of the header's own hash, or nothing compared:
    /// the relayer would pay for a transaction the validator refuses.
    #[test]
    fn a_header_that_does_not_hash_to_the_proven_hash_is_not_sent() {
        let checkpoint = checkpoint();
        let answer = finality();
        let data = data(&answer).unwrap();
        let make =
            |block: Option<&Value>| update(&checkpoint.network, &checkpoint.committee, data, block);
        make(Some(&block())).unwrap();

        // One member altered; the node still says the proven hash.
        for member in ["stateRoot", "receiptsRoot", "parentHash"] {
            let mut altered = block();
            altered[member] = json(&format!("\"0x{}\"", "ab".repeat(32)));
            assert_eq!(altered["hash"], BLOCK);
            let why = refusal(make(Some(&altered)));
            assert!(
                why.contains("does not hash to the hash the beacon header proves"),
                "{why}"
            );
        }
        let mut altered = block();
        altered["number"] = json("\"0xbcf17b\"");
        let why = refusal(make(Some(&altered)));
        assert!(why.contains("does not hash to"), "{why}");
        // A header without its last member (as a relayer that knew 22
        // members, or a node that left one out, would make it).
        let mut shorter = block();
        shorter.as_object_mut().unwrap().remove("slotNumber");
        let why = refusal(make(Some(&shorter)));
        assert!(why.contains("does not hash to"), "{why}");
        // No block at all.
        let why = refusal(make(None));
        assert!(why.contains("needs the execution block"), "{why}");
        // And the check alone: only the header that hashes to it.
        assert!(header_of(&block(), BLOCK).is_ok());
        assert!(header_of(&block(), &format!("0x{}", "ab".repeat(32))).is_err());
    }

    /// BEFORE GLOAS the witness is made of the beacon answer alone: the
    /// update of Sepolia's last period before the fork (1378, with the
    /// next committee left out of the saved answer) is what core keeps of
    /// it, less the next committee, and passes with its signature.
    #[test]
    fn before_gloas_the_payload_header_is_made_of_the_beacon_answer_alone() {
        let saved = include_str!("../../../core/fixtures/sepolia-before.json");
        let Witness::Update(mut kept) = serde_json::from_str(saved).unwrap() else {
            panic!()
        };
        let answer = json(include_str!("../tests/data/sepolia-update-1378.json"));
        let data = data(&answer).unwrap();
        assert_eq!(
            built_on(&kept.network, update_header(data).unwrap()).unwrap(),
            None
        );
        let signing = committee_of(1378, &Witness::Update(kept.clone())).unwrap();
        let made = update(&kept.network, &signing, data, None).unwrap();
        let Fact::Update(fact) = made.check().unwrap() else {
            panic!()
        };
        assert_eq!(
            (fact.finalized_slot, fact.next_committee),
            (11_290_112, None)
        );
        assert_eq!(fact.execution.block_number, 11_849_735);
        kept.next = None;
        kept.next_branch = vec![];
        assert_eq!(
            serde_json::to_value(&made).unwrap(),
            serde_json::to_value(Witness::Update(kept)).unwrap()
        );
    }

    /// THE FORM IS THE SCHEDULE'S, as the validator will read it: when
    /// the relay's schedule and the node's answer disagree about the fork
    /// of a slot, nothing is made.
    #[test]
    fn the_form_follows_the_relays_schedule() {
        let checkpoint = checkpoint();
        // A schedule without the Gloas fork, and a Gloas answer.
        let mut without = checkpoint.network.clone();
        without.forks.pop();
        let answer = finality();
        let made = update(
            &without,
            &checkpoint.committee,
            data(&answer).unwrap(),
            Some(&block()),
        );
        let why = refusal(made);
        assert!(why.contains("carries no payload header"), "{why}");
        // A schedule whose Gloas fork is a period early, and the answer
        // of a slot before the real fork.
        let mut early = checkpoint.network.clone();
        early.forks[3].epoch -= 256;
        let answer = json(include_str!("../tests/data/sepolia-update-1378.json"));
        let made = update(&early, &checkpoint.committee, data(&answer).unwrap(), None);
        let why = refusal(made);
        assert!(why.contains("disagree about the fork"), "{why}");
    }

    /// The signing committee is the one of the signature's period, out of
    /// an earlier proof: its own, or the next one it names.
    #[test]
    fn the_committee_is_picked_by_the_signatures_period() {
        let checkpoint = checkpoint();
        let period = checkpoint.header.slot / PERIOD;
        let earlier = Witness::Bootstrap(checkpoint.clone());
        assert_eq!(period, 1445);
        assert_eq!(
            committee_of(period, &earlier).unwrap().aggregate_pubkey,
            checkpoint.committee.aggregate_pubkey
        );
        assert!(committee_of(period + 1, &earlier).is_err());
        let saved = include_str!("../../../core/fixtures/sepolia-before.json");
        let earlier: Witness = serde_json::from_str(saved).unwrap();
        let Witness::Update(u) = &earlier else {
            panic!()
        };
        let of = |period| committee_of(period, &earlier).map(|c| c.aggregate_pubkey);
        assert_eq!(of(1378).unwrap(), u.committee.aggregate_pubkey);
        assert_eq!(of(1379).unwrap(), u.next.as_ref().unwrap().aggregate_pubkey);
        assert_ne!(of(1378).unwrap(), of(1379).unwrap());
        assert!(of(1377).is_err() && of(1380).is_err());
    }
}

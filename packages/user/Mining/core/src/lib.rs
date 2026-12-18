//! Merged mining of psi (gofractally/psibase#2506; the design book's
//! psi.md, "Merged mining"): what a proof is, how it is checked, the
//! target and the windows. Nothing here reads the chain: the service, the
//! query service, the pool program and the page's plugin all use it.
//!
//! THE LAYOUT IS NAMECOIN'S auxiliary proof of work, read from its source
//! (namecoin-core `src/auxpow.h`, `src/auxpow.cpp`: `CAuxPow::check`,
//! `CAuxPow::getExpectedIndex`, `CAuxPow::CheckMerkleBranch`):
//!
//! * in the script of the coinbase's first input: `fa be 6d 6d`, then the
//!   root of the tree of auxiliary chains (32 bytes, THE REVERSE of the
//!   bytes the hash function gives), then the tree's size (u32,
//!   little-endian) and a nonce (u32, little-endian);
//! * a chain's leaf is at the place its number and the nonce give
//!   ([`slot`]), in a tree of exactly `size` leaves, `size` a power of two;
//! * a node is the double SHA-256 of its two children as the hash
//!   function gives them; the coinbase's leaf in the header's tree is its
//!   transaction id, at place 0.
//!
//! Where this differs from Namecoin, on purpose:
//!
//! * the leaf is the [`commitment`], not a block's hash;
//! * the mark `fa be 6d 6d` is REQUIRED, exactly once (Namecoin also takes
//!   a coinbase without it whose root starts in the first 20 bytes);
//! * the coinbase is bounded, must be a transaction of one input that
//!   spends nothing, and is never 64 bytes long (see [`check`]);
//! * the parent header's version is not read: this chain has no version
//!   bits to tell apart from (psi.md PS-R7).
#![allow(non_snake_case)]

pub mod testing;
#[cfg(test)]
mod tests;

/// THE SERVICE'S UI EVENTS (gofractally/psibase#2550): declarations only.
/// The service emits a value; the page's plugin decodes the same value
/// and replaces what it holds with it.
pub mod ui {
    use psibase::AccountNumber;

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum MiningUi {
        /// WHAT `account` HAS EARNED AND NOT CLAIMED IS NOW `amount` of
        /// `token` (its smallest units): the whole amount after a proof
        /// of the account was credited, and 0 after its claim. Sent to
        /// that account only. It replaces what a reader held: nothing is
        /// to be asked of the node because of it.
        #[bit(0)]
        Earned {
            account: AccountNumber,
            token: u32,
            amount: u64,
        },
    }
}

pub type Hash = [u8; 32];
/// A 256-bit number, most significant byte first: the order it is shown
/// in, and the order in which a byte comparison is a number comparison.
pub type Target = [u8; 32];

pub const HEADER_LEN: usize = 80;
/// Where the merkle root lies in a header.
pub const ROOT_AT: usize = 36;
/// The mark before the auxiliary root (namecoin-core `pchMergedMiningHeader`).
pub const MAGIC: [u8; 4] = [0xfa, 0xbe, b'm', b'm'];
/// THE MOST BYTES OF A COINBASE. A pool's coinbase with one or a few
/// outputs is a few hundred bytes (the published one in the tests is
/// 269); one that pays many miners in its outputs is larger. 8 KiB keeps
/// the whole action near 10 KiB, which a service of one 64 KiB page holds
/// once packed and once unpacked.
pub const MAX_COINBASE: usize = 8192;
/// The most levels from the coinbase to the header's root. The place is
/// always 0, so the depth is all the path says; 32 levels is 2^32
/// transactions, more than any block of any chain holds.
pub const MAX_TX_PATH: usize = 32;
/// The most levels of the tree of auxiliary chains: Namecoin's own limit
/// (`vChainMerkleBranch.size() > 30`), which keeps `size` in a u32.
pub const MAX_AUX_PATH: usize = 30;
/// The most block ids the service keeps to check commitments against
/// (see the service's `chain::recent_block`): at most one each
/// [`Rules::note_step`] blocks, so these cover the freshness limit.
pub const NOTED_MOST: usize = 9;

/// Why a proof is refused. Short fixed texts: they are a service's
/// constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    HeaderLength,
    CoinbaseLength,
    PathLength,
    Coinbase,
    Magic,
    TreeSize,
    AuxRoot,
    TxRoot,
    Commitment,
    Work,
}

impl Refusal {
    pub fn message(self) -> &'static str {
        match self {
            Refusal::HeaderLength => "a header is 80 bytes",
            Refusal::CoinbaseLength => "the coinbase is too long, empty, or 64 bytes",
            Refusal::PathLength => "a path is too long",
            Refusal::Coinbase => "the coinbase is not a transaction of one input that spends nothing",
            Refusal::Magic => "the coinbase must carry the merged mining mark exactly once, with a root, a size and a nonce after it",
            Refusal::TreeSize => "the size in the coinbase is not that of the path given",
            Refusal::AuxRoot => "the commitment is not under the root in the coinbase",
            Refusal::TxRoot => "the coinbase is not under the header's merkle root",
            Refusal::Commitment => "the header's merkle root is not the commitment",
            Refusal::Work => "the header's hash is above the target",
        }
    }
}

/// THE PROOF, in its two forms (psi.md "A proof", "A direct proof"). One
/// encoding, one check ([`check`]), one action.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub enum Proof {
    /// A pool's: the commitment is in the coinbase of the block the
    /// header is of.
    Pool(PoolProof),
    /// A miner's that mines nothing else: the header's merkle root is
    /// the commitment.
    Direct(DirectProof),
}

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct PoolProof {
    /// 80 bytes.
    #[psio(max = 80)]
    pub header: Vec<u8>,
    /// The coinbase as its transaction id hashes it (no witness).
    #[psio(max = 8192)]
    pub coinbase: Vec<u8>,
    /// From the coinbase's id to the header's merkle root. The coinbase
    /// is the first transaction: every one of these is the right-hand
    /// child.
    #[psio(max = 32)]
    pub txPath: Vec<Hash>,
    /// From the commitment to the root in the coinbase.
    #[psio(max = 30)]
    pub auxPath: Vec<Hash>,
}

#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct DirectProof {
    /// 80 bytes.
    #[psio(max = 80)]
    pub header: Vec<u8>,
}

impl Proof {
    pub fn header(&self) -> &[u8] {
        match self {
            Proof::Pool(p) => &p.header,
            Proof::Direct(p) => &p.header,
        }
    }
}

pub fn sha256(bytes: &[u8]) -> Hash {
    psibase::sha256(bytes)
}

pub fn sha256d(bytes: &[u8]) -> Hash {
    sha256(&sha256(bytes))
}

pub fn node(left: &Hash, right: &Hash) -> Hash {
    let mut both = [0u8; 64];
    both[..32].copy_from_slice(left);
    both[32..].copy_from_slice(right);
    sha256d(&both)
}

/// `sha256(chain id ‖ block id ‖ account)`: 32, 32 and 8 bytes, the
/// account as its number, little-endian (as it is packed everywhere).
pub fn commitment(chain_id: &Hash, block_id: &Hash, account: u64) -> Hash {
    let mut bytes = [0u8; 72];
    bytes[..32].copy_from_slice(chain_id);
    bytes[32..64].copy_from_slice(block_id);
    bytes[64..].copy_from_slice(&account.to_le_bytes());
    sha256(&bytes)
}

/// The number of the block an id is of: an id's first four bytes,
/// big-endian.
pub fn block_num(block_id: &Hash) -> u32 {
    u32::from_be_bytes([block_id[0], block_id[1], block_id[2], block_id[3]])
}

/// The place of a chain's leaf in a tree of `2^height` leaves
/// (namecoin-core `CAuxPow::getExpectedIndex`, the same arithmetic).
pub fn slot(nonce: u32, chain_number: u32, height: u32) -> u32 {
    let modulus = 1u64 << height;
    let mut rand = u64::from(nonce);
    rand = (rand * 1103515245 + 12345) % modulus;
    rand += u64::from(chain_number);
    rand = (rand * 1103515245 + 12345) % modulus;
    rand as u32
}

/// The root above `leaf` at `index` (namecoin-core `CheckMerkleBranch`).
pub fn climb(leaf: &Hash, path: &[Hash], mut index: u32) -> Hash {
    let mut hash = *leaf;
    for sibling in path {
        hash = if index & 1 == 1 {
            node(sibling, &hash)
        } else {
            node(&hash, sibling)
        };
        index >>= 1;
    }
    hash
}

/// The script of a coinbase's one input. The coinbase is in the form its
/// id is the hash of: version, ONE input (a count of 0 there is the
/// witness form's marker and is refused), the outpoint of an input that
/// spends nothing (32 zero bytes, ffffffff), the script's length, the
/// script. What follows the script is not read.
pub fn coinbase_script(coinbase: &[u8]) -> Result<&[u8], Refusal> {
    const NO_OUTPOINT_END: usize = 4 + 1 + 36;
    if coinbase.len() < NO_OUTPOINT_END + 1 || coinbase[4] != 1 {
        return Err(Refusal::Coinbase);
    }
    if coinbase[5..37].iter().any(|b| *b != 0) || coinbase[37..41] != [0xff; 4] {
        return Err(Refusal::Coinbase);
    }
    // The script's length: a CompactSize. Nothing longer than the
    // coinbase's bound fits, so the 5- and 9-byte forms never do.
    let (length, at) = match coinbase[41] {
        n @ 0..=0xfc => (n as usize, 42),
        0xfd => match coinbase.get(42..44) {
            Some(b) => (u16::from_le_bytes([b[0], b[1]]) as usize, 44),
            None => return Err(Refusal::Coinbase),
        },
        _ => return Err(Refusal::Coinbase),
    };
    coinbase.get(at..at + length).ok_or(Refusal::Coinbase)
}

/// What the mark in a coinbase's script is followed by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuxTag {
    /// As the hash function gives it (the script holds its reverse).
    pub root: Hash,
    pub size: u32,
    pub nonce: u32,
}

/// The one mark in a script and what follows it. Refused: no mark, a
/// second mark anywhere in the script (as Namecoin searches: from one
/// byte after the first), or fewer than 40 bytes after it.
pub fn aux_tag(script: &[u8]) -> Result<AuxTag, Refusal> {
    let mut marks = script
        .windows(4)
        .enumerate()
        .filter(|(_, w)| *w == MAGIC)
        .map(|(at, _)| at);
    let (Some(at), None) = (marks.next(), marks.next()) else {
        return Err(Refusal::Magic);
    };
    let Some(tag) = script.get(at + 4..at + 44) else {
        return Err(Refusal::Magic);
    };
    let mut root = [0u8; 32];
    root.copy_from_slice(&tag[..32]);
    root.reverse();
    Ok(AuxTag {
        root,
        size: u32::from_le_bytes([tag[32], tag[33], tag[34], tag[35]]),
        nonce: u32::from_le_bytes([tag[36], tag[37], tag[38], tag[39]]),
    })
}

/// Whether a hash, as the hash function gives it (a number, least
/// significant byte first, as bitcoin reads it), is at most the target.
pub fn meets(hash: &Hash, target: &Target) -> bool {
    hash.iter().rev().le(target.iter())
}

/// THE CHECK OF A PROOF, all of it that needs no chain: the lengths, that
/// the header carries `commitment` in the way its form says, and that the
/// header's hash is at most `target`. Answers the header's hash, which is
/// what is paid for once.
///
/// WHY ONE HEADER CARRIES ONE COMMITMENT, which is what lets the paid-for
/// hashes of a window be deleted when it is paid (a header cannot return
/// with a second commitment, to a block of a later window):
///
/// * direct: the root field is the commitment;
/// * pool: the coinbase is at place 0, so only the depth of its path is
///   free, and a node of the tree's left edge could be shown as "the
///   coinbase" of a shorter path only if its 64 bytes (two hashes) were
///   accepted as a coinbase. They are not: A COINBASE OF 64 BYTES IS
///   REFUSED, and one must begin as a transaction of one input that
///   spends nothing. The script holds the mark once, so one root, size
///   and nonce; `size` fixes the depth of the commitment's path and
///   [`slot`] its place;
/// * both at once: a root that is `sha256` of 72 bytes and also the
///   double hash of a coinbase or of a node needs a collision.
pub fn check(
    proof: &Proof,
    commitment: &Hash,
    chain_number: u32,
    target: &Target,
) -> Result<Hash, Refusal> {
    let header = proof.header();
    if header.len() != HEADER_LEN {
        return Err(Refusal::HeaderLength);
    }
    let root: &[u8] = &header[ROOT_AT..ROOT_AT + 32];
    match proof {
        Proof::Direct(_) => {
            if root != commitment {
                return Err(Refusal::Commitment);
            }
        }
        Proof::Pool(pool) => {
            if pool.coinbase.is_empty()
                || pool.coinbase.len() > MAX_COINBASE
                || pool.coinbase.len() == 64
            {
                return Err(Refusal::CoinbaseLength);
            }
            if pool.txPath.len() > MAX_TX_PATH || pool.auxPath.len() > MAX_AUX_PATH {
                return Err(Refusal::PathLength);
            }
            let tag = aux_tag(coinbase_script(&pool.coinbase)?)?;
            let height = pool.auxPath.len() as u32;
            if tag.size != 1u32 << height {
                return Err(Refusal::TreeSize);
            }
            if climb(
                commitment,
                &pool.auxPath,
                slot(tag.nonce, chain_number, height),
            ) != tag.root
            {
                return Err(Refusal::AuxRoot);
            }
            if climb(&sha256d(&pool.coinbase), &pool.txPath, 0)[..] != *root {
                return Err(Refusal::TxRoot);
            }
        }
    }
    let hash = sha256d(header);
    if !meets(&hash, target) {
        return Err(Refusal::Work);
    }
    Ok(hash)
}

// ---------------------------------------------------------------------
// Targets: exact 256-bit integers.

/// 256 bits as four 64-bit limbs, least significant first.
fn limbs(t: &Target) -> [u64; 4] {
    let mut out = [0u64; 4];
    for (i, limb) in out.iter_mut().enumerate() {
        let at = 32 - 8 * (i + 1);
        *limb = u64::from_be_bytes(t[at..at + 8].try_into().unwrap());
    }
    out
}

fn target_of(limbs: [u64; 4]) -> Target {
    let mut out = [0u8; 32];
    for (i, limb) in limbs.iter().enumerate() {
        let at = 32 - 8 * (i + 1);
        out[at..at + 8].copy_from_slice(&limb.to_be_bytes());
    }
    out
}

pub const MAX_TARGET: Target = [0xff; 32];

/// `t * mul / div`, rounded down, or [`MAX_TARGET`] if it does not fit.
/// `div` is not 0.
pub fn mul_div(t: &Target, mul: u64, div: u64) -> Target {
    // t * mul: 320 bits.
    let mut wide = [0u64; 5];
    let mut carry = 0u128;
    for (i, limb) in limbs(t).iter().enumerate() {
        let product = u128::from(*limb) * u128::from(mul) + carry;
        wide[i] = product as u64;
        carry = product >> 64;
    }
    wide[4] = carry as u64;
    // / div, from the top.
    let mut remainder = 0u128;
    for limb in wide.iter_mut().rev() {
        let part = (remainder << 64) | u128::from(*limb);
        *limb = (part / u128::from(div)) as u64;
        remainder = part % u128::from(div);
    }
    if wide[4] != 0 {
        return MAX_TARGET;
    }
    target_of([wide[0], wide[1], wide[2], wide[3]])
}

/// The rules a chain's mining runs by: set once, when it is started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    /// Blocks in a window.
    pub window_blocks: u32,
    /// The freshness limit, in blocks: at most a window.
    pub freshness: u32,
    /// The blocks one proof is wanted in (60, at a block a second, is
    /// the book's one proof a minute).
    pub proof_blocks: u32,
    /// The easiest the target ever is.
    pub easiest: Target,
}

impl Rules {
    pub fn valid(&self) -> bool {
        self.window_blocks > 0
            && self.proof_blocks > 0
            && self.freshness > 0
            && self.freshness <= self.window_blocks
            && self.easiest != [0u8; 32]
    }
    pub fn window_of(&self, block: u32) -> u32 {
        block / self.window_blocks
    }
    /// The last block of a window.
    pub fn last_block(&self, window: u32) -> u64 {
        (u64::from(window) + 1) * u64::from(self.window_blocks) - 1
    }
    /// The fewest blocks between two block ids the service notes: an
    /// eighth of the freshness limit (rounded up), so that the ids of the whole limit
    /// are at most [`NOTED_MOST`] however often noting is asked for.
    pub fn note_step(&self) -> u32 {
        self.freshness.div_ceil(8).max(1)
    }
    /// How old the newest noted block may get before whoever wants work
    /// should have another noted: half the freshness limit (and never
    /// sooner than the service would note one).
    pub fn note_due(&self) -> u32 {
        (self.freshness / 2).max(self.note_step())
    }
    /// Whether a block is within the freshness limit in the block now
    /// being made.
    pub fn fresh(&self, block: u32, now: u32) -> bool {
        block < now && now - block <= self.freshness
    }
    /// Whether a window can receive no more proofs in the block now being
    /// made: its last block is past the freshness limit.
    pub fn closed(&self, window: u32, now: u32) -> bool {
        u64::from(now) > self.last_block(window) + u64::from(self.freshness)
    }
}

/// A window whose target is known, with the proofs it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub target: Target,
    pub count: u32,
}

/// THE TARGET OF A WINDOW, from the target of the window before it
/// (`prev`) and the window before that (`closed`: its target and its
/// proofs).
///
/// The book says "from how many proofs the last had". The last window
/// still receives proofs for the freshness limit after the next one has
/// begun, and a window's target must be known at its first block. So the
/// count used is that of THE LAST WINDOW THAT IS CLOSED when this one
/// begins, two back; the freshness limit is at most a window so that it
/// always is.
///
/// The rate measured is `count` proofs at `closed.target`; the target
/// that would have given the wanted number is `closed.target * wanted /
/// count`. It is taken, but no further from `prev` than four times
/// either way, never above the easiest and never 0. A window with no
/// proof moves the target four times easier. With no window two back
/// (mining has just started) the target stays.
pub fn next_target(rules: &Rules, prev: &Target, closed: Option<&Known>) -> Target {
    let Some(closed) = closed else {
        return *prev;
    };
    let up = mul_div(prev, 4, 1);
    let wanted = if closed.count == 0 {
        up
    } else {
        // window_blocks / (count * proof_blocks): both below 2^64.
        mul_div(
            &closed.target,
            u64::from(rules.window_blocks),
            u64::from(closed.count) * u64::from(rules.proof_blocks),
        )
    };
    let down = mul_div(prev, 1, 4);
    let mut next = wanted.clamp(down, up).min(rules.easiest);
    if next == [0u8; 32] {
        next[31] = 1;
    }
    next
}

/// The targets of windows `last + steps - 1` and `last + steps`, from
/// window `last` (`at`) and the one before it (`before`), when no window
/// after `last` has a proof. `steps` is at least 1.
///
/// THE LOOP IS BOUNDED whatever `steps` is: after two steps every window
/// used is empty, each step is four times easier, and from the hardest
/// target to the easiest is 128 such steps; once two windows running are
/// at the easiest, all later ones are.
pub fn roll(rules: &Rules, before: Option<Known>, at: Known, steps: u32) -> (Known, Known) {
    let (mut before, mut at) = (before, at);
    for done in 0..steps {
        let next = Known {
            target: next_target(rules, &at.target, before.as_ref()),
            count: 0,
        };
        let settled = done >= 2 && at.target == rules.easiest && next.target == rules.easiest;
        before = Some(at);
        at = next;
        if settled {
            break;
        }
    }
    (before.unwrap(), at)
}

/// The most windows whose target and proofs can be kept for
/// [`hash_rate`]: with the smallest row that is well under a megabyte.
pub const MAX_KEEP: u32 = 4096;

/// 320-bit numbers, least significant limb first.
type Wide = [u64; 5];

/// `a * b`, where the product is below 2^320.
fn wide_mul(a: &Wide, b: u128) -> Wide {
    let (low, high) = (b as u64, (b >> 64) as u64);
    let mut out: Wide = [0; 5];
    for (shift, factor) in [(0usize, low), (1, high)] {
        let mut carry = 0u128;
        for i in 0..5 - shift {
            let sum = u128::from(a[i]) * u128::from(factor) + u128::from(out[i + shift]) + carry;
            out[i + shift] = sum as u64;
            carry = sum >> 64;
        }
    }
    out
}

/// `target + 1`.
fn above(target: &Target) -> Wide {
    let l = limbs(target);
    let mut out: Wide = [l[0], l[1], l[2], l[3], 0];
    for limb in out.iter_mut() {
        let (sum, over) = limb.overflowing_add(1);
        *limb = sum;
        if !over {
            break;
        }
    }
    out
}

/// `floor(n / d)` by long division, a bit at a time; nothing if `d` is 0.
fn wide_div(n: &Wide, d: &Wide) -> Option<Wide> {
    if *d == [0; 5] {
        return None;
    }
    let less = |a: &Wide, b: &Wide| a.iter().rev().lt(b.iter().rev());
    let (mut quotient, mut remainder): (Wide, Wide) = ([0; 5], [0; 5]);
    for bit in (0..320).rev() {
        let mut over = 0;
        for limb in remainder.iter_mut() {
            let next = *limb >> 63;
            *limb = (*limb << 1) | over;
            over = next;
        }
        remainder[0] |= (n[bit / 64] >> (bit % 64)) & 1;
        if over == 1 || !less(&remainder, d) {
            let mut borrow = 0u64;
            for (r, d) in remainder.iter_mut().zip(d.iter()) {
                let (x, b1) = r.overflowing_sub(*d);
                let (y, b2) = x.overflowing_sub(borrow);
                *r = y;
                borrow = u64::from(b1 || b2);
            }
            quotient[bit / 64] |= 1 << (bit % 64);
        }
    }
    Some(quotient)
}

/// THE HASH RATE OF A WINDOW (psi.md PS-R10), in HASHES PER BLOCK OF THIS
/// CHAIN, rounded down: the hashes one proof takes on average at the
/// window's target, `2^256 / (target + 1)`, times its proofs, over the
/// window's length in blocks, as one exact division:
///
/// `floor(proofs * 2^256 / ((target + 1) * window_blocks))`
///
/// a 256-bit number, most significant byte first ([`MAX_TARGET`] if it
/// would not fit, which no target a proof can meet gives). PER BLOCK, not
/// per second: the service knows a window's length in blocks, and who
/// compares it with another chain's rate multiplies by this chain's
/// blocks a second.
pub fn hash_rate(target: &Target, proofs: u32, window_blocks: u32) -> Target {
    let numerator: Wide = [0, 0, 0, 0, u64::from(proofs)];
    match wide_div(
        &numerator,
        &wide_mul(&above(target), u128::from(window_blocks)),
    ) {
        Some([a, b, c, d, 0]) => target_of([a, b, c, d]),
        _ => MAX_TARGET,
    }
}

/// How often bitcoin aims to make a block, in seconds.
pub const BITCOIN_BLOCK_SECONDS: u64 = 600;
/// The time between two blocks of this chain, in seconds, as the node
/// makes them (its `BLOCK_INTERVAL`): what turns [`hash_rate`]'s "per
/// block" into "per second" for [`hash_share`].
pub const BLOCK_SECONDS: u64 = 1;

/// THIS CHAIN'S HASH RATE FOR A WINDOW OVER BITCOIN'S (psi.md "The hash
/// rate as a signal"), in PARTS PER BILLION, rounded down: 1,000,000,000
/// is as much hash power as mines bitcoin.
///
/// Ours: `proofs * 2^256 / (target + 1)` hashes over `window_blocks`
/// blocks of [`BLOCK_SECONDS`] each. Bitcoin's: `2^256 / (bitcoin_target
/// + 1)` hashes every [`BITCOIN_BLOCK_SECONDS`]. As one exact division:
///
/// `floor(proofs * (bitcoin_target + 1) * 600 * 10^9 /
///        ((target + 1) * window_blocks * 1))`
///
/// `u64::MAX` if it does not fit (more than eighteen billion times
/// bitcoin's).
pub fn hash_share(
    target: &Target,
    proofs: u32,
    window_blocks: u32,
    bitcoin_target: &Target,
) -> u64 {
    // proofs * 600 * 10^9 is below 2^72; a bitcoin target is below 2^224.
    let numerator = wide_mul(
        &above(bitcoin_target),
        u128::from(proofs) * u128::from(BITCOIN_BLOCK_SECONDS) * 1_000_000_000,
    );
    let divisor = wide_mul(
        &above(target),
        u128::from(window_blocks) * u128::from(BLOCK_SECONDS),
    );
    match wide_div(&numerator, &divisor) {
        Some([share, 0, 0, 0, 0]) => share,
        _ => u64::MAX,
    }
}

/// A target as the compact 32-bit form bitcoin's `bits` is, ROUNDED DOWN
/// (never easier than the target): for pool software that reads `bits`.
pub fn compact(target: &Target) -> u32 {
    let Some(first) = target.iter().position(|b| *b != 0) else {
        return 0;
    };
    let mut size = 32 - first;
    let mut mantissa = [0u8; 3];
    for (i, m) in mantissa.iter_mut().enumerate() {
        *m = target.get(first + i).copied().unwrap_or(0);
    }
    // The mantissa is signed: a top bit set needs one more byte.
    if mantissa[0] & 0x80 != 0 {
        mantissa = [0, mantissa[0], mantissa[1]];
        size += 1;
    }
    (size as u32) << 24
        | u32::from(mantissa[0]) << 16
        | u32::from(mantissa[1]) << 8
        | u32::from(mantissa[2])
}

/// The target a compact form stands for (sizes 3 to 32 with a positive
/// mantissa; what [`compact`] gives).
pub fn expand(bits: u32) -> Target {
    let size = (bits >> 24) as usize;
    let mut out = [0u8; 32];
    for i in 0..3 {
        let at = 32 + i;
        if size <= at && at - size < 32 {
            out[at - size] = (bits >> (8 * (2 - i))) as u8;
        }
    }
    out
}

/// How many hashes one proof takes on average at a target: `2^256 /
/// (target + 1)`, as a float for display.
pub fn expected_hashes(target: &Target) -> f64 {
    let value = target
        .iter()
        .fold(0f64, |acc, b| acc * 256.0 + f64::from(*b));
    2f64.powi(256) / (value + 1.0)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

pub fn unhex32(text: &str) -> Option<Hash> {
    unhex(text)?.try_into().ok()
}

// ---------------------------------------------------------------------
// What a pool hands back (namecoin-core `src/auxpow.h`, `CAuxPow`'s
// `SERIALIZE_METHODS`), for the program that takes it. Not used by the
// service.

/// A serialized auxiliary proof of work, taken apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuxPow {
    /// The coinbase WITHOUT its witness, whichever form it came in.
    pub coinbase: Vec<u8>,
    pub tx_path: Vec<Hash>,
    pub aux_path: Vec<Hash>,
    /// The place the sender says the chain has; the check derives its own.
    pub chain_index: u32,
    pub header: [u8; 80],
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let out = self.bytes.get(self.at..self.at.checked_add(n)?)?;
        self.at += n;
        Some(out)
    }
    fn compact_size(&mut self) -> Option<u64> {
        Some(match self.take(1)?[0] {
            0xfd => u64::from(u16::from_le_bytes(self.take(2)?.try_into().ok()?)),
            0xfe => u64::from(u32::from_le_bytes(self.take(4)?.try_into().ok()?)),
            0xff => u64::from_le_bytes(self.take(8)?.try_into().ok()?),
            n => u64::from(n),
        })
    }
    fn blob(&mut self) -> Option<&'a [u8]> {
        let n = self.compact_size()?;
        self.take(usize::try_from(n).ok()?)
    }
    fn hashes(&mut self, most: usize) -> Option<Vec<Hash>> {
        let n = self.compact_size()?;
        if n > most as u64 {
            return None;
        }
        (0..n)
            .map(|_| self.take(32).map(|h| h.try_into().unwrap()))
            .collect()
    }
}

/// The transaction at the start of `bytes`: its bytes without witness,
/// and how many bytes it took.
fn transaction(bytes: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut r = Reader { bytes, at: 0 };
    let mut plain = r.take(4)?.to_vec();
    let witness = bytes.get(4..6) == Some(&[0, 1]);
    if witness {
        r.take(2)?;
    }
    let body = r.at;
    let inputs = r.compact_size()?;
    for _ in 0..inputs {
        r.take(36)?;
        r.blob()?;
        r.take(4)?;
    }
    for _ in 0..r.compact_size()? {
        r.take(8)?;
        r.blob()?;
    }
    plain.extend_from_slice(&bytes[body..r.at]);
    if witness {
        for _ in 0..inputs {
            for _ in 0..r.compact_size()? {
                r.blob()?;
            }
        }
    }
    plain.extend_from_slice(r.take(4)?);
    Some((plain, r.at))
}

impl AuxPow {
    /// From the bytes `submitauxblock` is given: the coinbase, a block
    /// hash nobody checks (32 bytes), the coinbase's path and its place
    /// (i32, ignored: it is 0), the chain's path and its place, the
    /// 80-byte parent header. Nothing may follow.
    pub fn parse(bytes: &[u8]) -> Option<AuxPow> {
        let (coinbase, used) = transaction(bytes)?;
        let mut r = Reader { bytes, at: used };
        r.take(32)?;
        let tx_path = r.hashes(MAX_TX_PATH)?;
        r.take(4)?;
        let aux_path = r.hashes(MAX_AUX_PATH)?;
        let chain_index = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
        let header: [u8; 80] = r.take(80)?.try_into().ok()?;
        (r.at == bytes.len()).then_some(AuxPow {
            coinbase,
            tx_path,
            aux_path,
            chain_index,
            header,
        })
    }

    pub fn into_proof(self) -> Proof {
        Proof::Pool(PoolProof {
            header: self.header.to_vec(),
            coinbase: self.coinbase,
            txPath: self.tx_path,
            auxPath: self.aux_path,
        })
    }
}

// ---------------------------------------------------------------------
// The bitcoin relay's rows, as the service's `hashShare` reads them.

/// What `btcrelay` (apps/btc-relay/service) answers to `findState` and
/// `findAt`: its `RelayTable` and `HeaderTable` rows, mirrored by hand.
pub mod btcrelay {
    /// The relay's state (its `RelayTable` row).
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Relay {
        pub network: String,
        pub checkpoint: String,
        pub checkpoint_height: u32,
        /// The selected chain's newest header: its block hash (hex) and height.
        pub tip: String,
        pub height: u32,
        pub required: u32,
        pub protected_height: u32,
        pub paused: bool,
        pub reason: String,
    }

    /// A header the relay holds (its `HeaderTable` row).
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct HeaderRow {
        pub id: String,
        pub parent: String,
        pub height: u32,
        /// The 80 bytes, as hex.
        pub raw: String,
        pub chainwork: String,
        pub times: Vec<u32>,
        pub epoch_start: u32,
    }

    /// The two reads, as another service calls them.
    #[psibase::service(name = "btcrelay", dispatch = false)]
    #[allow(non_snake_case, unused_variables)]
    mod service {
        /// The relay's state, or none before it is set up.
        #[action]
        fn findState() -> Option<crate::btcrelay::Relay> {
            unimplemented!()
        }
        /// The header at a height of the selected chain, or none.
        #[action]
        fn findAt(height: u32) -> Option<crate::btcrelay::HeaderRow> {
            unimplemented!()
        }
    }
}

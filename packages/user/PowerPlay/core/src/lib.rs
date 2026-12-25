//! POWERPLAY'S RULES, with no chain access: what the mining service
//! checks, and what a miner works out before sending.
//!
//! A ROUND is a window of [`WINDOW_SECONDS`] of chain time, numbered from
//! 1970. A round that somebody opens has a seed nobody could know before
//! it began ([`round_seed`]), and from the seed a program
//! (`powerplay-generator`): a function `F` of 64 bits that is the
//! round's own.
//!
//! A TRY is a number, the nonce. For an account in a round:
//!
//! ```text
//! ticket = seed (32) | difficulty (1) | account (8, little-endian)
//! input  = the last 8 bytes of sha256(INPUT | ticket | nonce), little-endian
//! (low, high) = F(input)
//! digest = sha256(FINAL | ticket | nonce | low | high)
//! ```
//!
//! A WIN is a try whose digest, read as a number, is below
//! `2^(256 - difficulty)`. Its WEIGHT says by how much ([`weight`]):
//! 10,000 at the line, twice that for a digest half as large, and no
//! more than a thousand times it.
//!
//! A round takes wins while it is the current window and through the
//! one after (a win found at the last second still counts). Then its pot
//! is shared by weight ([`share`]).

pub mod ui {
    use psibase::AccountNumber;

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum PowerPlayUi {
        /// A ROUND WAS OPENED: everything a miner needs to work on it.
        /// Public. `program` is the SHA-256 of the round's program AS THE
        /// CHAIN STORES IT: the module in one Brotli stream, not compressed
        /// (`psibase::code_not_compressed`), which is the hash the chain
        /// knows the code by. A miner makes the module from `seed`, puts it
        /// in the same form and compares.
        #[bit(0)]
        Round {
            window: u32,
            seed: [u8; 32],
            difficulty: u8,
            program: [u8; 32],
            token: u32,
            pot: u64,
        },
        /// A ROUND'S TOTALS AFTER A WIN: the weight and the count of all
        /// its wins, its smallest digest so far and whose it is. Public.
        /// It replaces what a reader held for the round.
        #[bit(1)]
        Total {
            window: u32,
            weight: u64,
            wins: u32,
            best: [u8; 32],
            finder: AccountNumber,
        },
        /// WHAT `account` HOLDS IN A ROUND: the weight of its wins, and
        /// the least nonce its next win may have; with what its share
        /// is worked out from, as the round stands: the round's token
        /// and pot (fixed when it opened) and the weight of all its
        /// wins (`Total` says each later one). `weight` 0: the round
        /// was credited and nothing of it is held; the rest is 0 too.
        /// To that account only.
        #[bit(2)]
        Held {
            window: u32,
            account: AccountNumber,
            weight: u64,
            next: u64,
            token: u32,
            pot: u64,
            total: u64,
        },
        /// WHAT `account` HAS EARNED AND NOT CLAIMED IS NOW `amount` of
        /// `token` (its smallest units), after a round was credited to
        /// it. (`Paid` says when it is paid out.) To that account only.
        #[bit(3)]
        Earned {
            account: AccountNumber,
            token: u32,
            amount: u64,
        },
        /// WHAT A ROUND OPENED FROM NOW ON SHARES: `pot` of `token` (its
        /// smallest units). Said when mining is started and when the
        /// pot is set. Public.
        #[bit(4)]
        Pot { token: u32, pot: u64 },
        /// NOTHING IS KEPT OF A ROUND ANY MORE: every share of it is
        /// credited, or nobody won in it and it is two rounds old.
        /// Public.
        #[bit(5)]
        Gone { window: u32 },
        /// `account` WAS PAID ALL IT HAD EARNED, which was of `token`:
        /// nothing of it is earned and not claimed now, and `paid` is
        /// all it has ever been paid of that token (its smallest units).
        /// To that account only.
        #[bit(6)]
        Paid {
            account: AccountNumber,
            token: u32,
            paid: u64,
        },
    }
}

pub type Hash = [u8; 32];

/// A window: seven minutes.
pub const WINDOW_SECONDS: u32 = 420;
/// The wins a round is steered to: one each 15 seconds.
pub const TARGET_WINS: u32 = WINDOW_SECONDS / 15;
/// One try in 16: no setting of the service is easier. (The least a
/// network's rounds are at is the service's own setting, `least`.)
pub const MIN_DIFFICULTY: u8 = 4;
pub const MAX_DIFFICULTY: u8 = 64;
/// The most a round's difficulty differs from the one before it.
pub const MAX_STEP: u8 = 3;
/// The weight of a win exactly at the line.
pub const WEIGHT_SCALE: u64 = 10_000;
/// No win weighs more: a thousand times the line.
pub const MAX_WEIGHT: u64 = 1_000 * WEIGHT_SCALE;
/// The most rounds one `collect` credits an account, the oldest first.
pub const MAX_COLLECT: usize = 8;
/// The wins one action may carry. Each is a run of the round's program,
/// paid for by the sender.
pub const MAX_BATCH: usize = 16;

pub const TICKET_BYTES: usize = 41;
pub const INPUT: &[u8] = b"powerplay/share-input/v1\0";
pub const FINAL: &[u8] = b"powerplay/share-final/v1\0";
const ROUND: &[u8] = b"powerplay/round/v1\0";

/// The window a time is in.
pub fn window_of(seconds: u32) -> u32 {
    seconds / WINDOW_SECONDS
}

/// A round takes wins in its own window and in the next.
pub fn takes(window: u32, now: u32) -> bool {
    now == window || now == window.wrapping_add(1)
}

/// From then on its pot can be shared: no win can still change it.
pub fn closed(window: u32, now: u32) -> bool {
    now > window.saturating_add(1)
}

/// A ROUND'S SEED: this chain, the window, the newest block when the
/// round was opened (which nobody had before the window began), and the
/// smallest digest of the round opened before it.
pub fn round_seed(chain: &Hash, window: u32, head: &Hash, parent: &Hash) -> Hash {
    let mut bytes = Vec::with_capacity(ROUND.len() + 100);
    bytes.extend_from_slice(ROUND);
    bytes.extend_from_slice(chain);
    bytes.extend_from_slice(&window.to_le_bytes());
    bytes.extend_from_slice(head);
    bytes.extend_from_slice(parent);
    psibase::sha256(&bytes)
}

/// Whose tries, in which round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket {
    pub seed: Hash,
    pub difficulty: u8,
    pub owner: u64,
}

impl Ticket {
    pub fn bytes(&self) -> [u8; TICKET_BYTES] {
        let mut bytes = [0; TICKET_BYTES];
        bytes[..32].copy_from_slice(&self.seed);
        bytes[32] = self.difficulty;
        bytes[33..].copy_from_slice(&self.owner.to_le_bytes());
        bytes
    }

    fn message(&self, domain: &[u8], nonce: u64) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(domain.len() + TICKET_BYTES + 24);
        bytes.extend_from_slice(domain);
        bytes.extend_from_slice(&self.bytes());
        bytes.extend_from_slice(&nonce.to_le_bytes());
        bytes
    }

    /// What the round's program is given for a nonce.
    pub fn input(&self, nonce: u64) -> u64 {
        let digest = psibase::sha256(&self.message(INPUT, nonce));
        u64::from_le_bytes(digest[24..].try_into().unwrap())
    }

    /// A try's digest, from what the program answered.
    pub fn digest(&self, nonce: u64, low: u64, high: u64) -> Hash {
        let mut bytes = self.message(FINAL, nonce);
        bytes.extend_from_slice(&low.to_le_bytes());
        bytes.extend_from_slice(&high.to_le_bytes());
        psibase::sha256(&bytes)
    }
}

/// `value * by`, one limb longer. Limbs are least significant first.
fn times(value: &[u32; 8], by: u32) -> [u32; 9] {
    let mut product = [0; 9];
    let mut carry = 0u64;
    for (limb, out) in value.iter().zip(product.iter_mut()) {
        carry += u64::from(*limb) * u64::from(by);
        *out = carry as u32;
        carry >>= 32;
    }
    product[8] = carry as u32;
    product
}

/// THE WEIGHT OF A DIGEST at a difficulty: 0 if it is no win, else
/// `floor(10,000 * 2^(256 - difficulty) / (digest + 1))`, at most
/// [`MAX_WEIGHT`]. In whole numbers: it is what a pot is shared by.
pub fn weight(digest: &Hash, difficulty: u8) -> u64 {
    // The digest as a number, least significant limb first.
    let mut number = [0u32; 8];
    for (limb, bytes) in number.iter_mut().rev().zip(digest.chunks_exact(4)) {
        *limb = u32::from_be_bytes(bytes.try_into().unwrap());
    }
    // A win has `difficulty` leading zero bits.
    let line = 256 - usize::from(difficulty);
    if (line..256).any(|bit| number[bit / 32] >> (bit % 32) & 1 != 0) {
        return 0;
    }
    // digest + 1. A win is below 2^256 - 1 unless the difficulty is 0,
    // where every digest wins and the largest is the line itself.
    let mut carry = true;
    for limb in number.iter_mut() {
        let (sum, over) = limb.overflowing_add(u32::from(carry));
        *limb = sum;
        carry = over;
    }
    if carry {
        return WEIGHT_SCALE;
    }
    // The largest w with w * (digest + 1) <= 10,000 * 2^line.
    let mut bound = [0u32; 9];
    bound[line / 32] = (WEIGHT_SCALE as u32) << (line % 32);
    if line % 32 != 0 && line / 32 + 1 < 9 {
        bound[line / 32 + 1] = (WEIGHT_SCALE as u32) >> (32 - line % 32);
    }
    let fits = |w: u64| {
        let product = times(&number, w as u32);
        product.iter().rev().le(bound.iter().rev())
    };
    let (mut low, mut high) = (WEIGHT_SCALE, MAX_WEIGHT + 1);
    while high - low > 1 {
        let middle = (low + high) / 2;
        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

/// THE NEXT ROUND'S DIFFICULTY, from the wins the round before it took in
/// its own window: a bit harder for each doubling past one and a half
/// times [`TARGET_WINS`], a bit easier for each halving below three
/// quarters of it, [`MAX_STEP`] at most; then a bit easier for each
/// window since in which no round was opened at all. Never easier than
/// `least`: with few miners, or one who comes and goes, the rule alone
/// sinks until every spin of one browser wins, and a win is to be an
/// occasional find.
pub fn adjust(difficulty: u8, wins: u32, empty: u32, least: u8) -> u8 {
    let wins = u64::from(wins);
    let target = u64::from(TARGET_WINS);
    let mut next = difficulty;
    for step in 0..u32::from(MAX_STEP) {
        if wins * 2 > (target * 3) << step {
            next = next.saturating_add(1);
        } else if (wins * 4) << step < target * 3 {
            next = next.saturating_sub(1);
        }
    }
    next.saturating_sub(empty.min(255) as u8)
        .max(least)
        .clamp(MIN_DIFFICULTY, MAX_DIFFICULTY)
}

/// WHAT A WEIGHT IS PAID of a round's pot, rounded down: what the
/// rounding leaves stays with the service.
pub fn share(pot: u64, weight: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    (u128::from(pot) * u128::from(weight) / u128::from(total)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest_of(number: u128, shift: u32) -> Hash {
        // number * 2^shift, as 32 bytes most significant first.
        let mut bytes = [0u8; 48];
        bytes[32..].copy_from_slice(&number.to_be_bytes());
        let mut wide = [0u8; 48];
        let (whole, bits) = ((shift / 8) as usize, shift % 8);
        for i in 0..48 {
            let from = i + whole;
            let this = if from < 48 { bytes[from] } else { 0 };
            let next = if from + 1 < 48 { bytes[from + 1] } else { 0 };
            wide[i] = if bits == 0 {
                this
            } else {
                this << bits | next >> (8 - bits)
            };
        }
        assert!(wide[..16].iter().all(|byte| *byte == 0));
        wide[16..].try_into().unwrap()
    }

    /// The number before a digest's.
    fn before(mut digest: Hash) -> Hash {
        for byte in digest.iter_mut().rev() {
            let (less, borrow) = byte.overflowing_sub(1);
            *byte = less;
            if !borrow {
                break;
            }
        }
        digest
    }

    #[test]
    fn a_win_is_a_digest_below_the_line() {
        for difficulty in [4u8, 5, 12, 31, 32, 33, 64] {
            let line = 256 - u32::from(difficulty);
            // The line itself is no win; the digest before it weighs the
            // scale; the one before half the line, twice the scale.
            assert_eq!(weight(&digest_of(1, line), difficulty), 0);
            assert_eq!(
                weight(&before(digest_of(1, line)), difficulty),
                WEIGHT_SCALE
            );
            assert_eq!(
                weight(&before(digest_of(1, line - 1)), difficulty),
                2 * WEIGHT_SCALE
            );
            // 512 times the scale exactly, and one digest later just under.
            assert_eq!(
                weight(&before(digest_of(1, line - 9)), difficulty),
                512 * WEIGHT_SCALE
            );
            assert_eq!(
                weight(&digest_of(1, line - 9), difficulty),
                512 * WEIGHT_SCALE - 1
            );
            // Past a thousand times: the most there is.
            assert_eq!(weight(&digest_of(1, line - 10), difficulty), MAX_WEIGHT);
            assert_eq!(weight(&[0; 32], difficulty), MAX_WEIGHT);
        }
        // With no difficulty every digest wins, the largest at the scale.
        assert_eq!(weight(&[0xff; 32], 0), WEIGHT_SCALE);
        assert_eq!(weight(&[0xff; 32], 1), 0);
    }

    #[test]
    fn a_weight_is_the_division_in_whole_numbers() {
        // Where the numbers fit a u128, against the division itself: a
        // difficulty of 160 leaves 96 bits, and digests of every size
        // below the line.
        let difficulty = 160u8;
        let line = 1u128 << 96;
        let mut state = 0x243f_6a88_85a3_08d3_u64;
        for bits in 1..96 {
            for _ in 0..40 {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let number = (u128::from(state) << 64 | u128::from(state.rotate_left(29)))
                    & ((1u128 << bits) - 1);
                let exact = (u128::from(WEIGHT_SCALE) * line / (number + 1))
                    .min(u128::from(MAX_WEIGHT)) as u64;
                assert_eq!(weight(&digest_of(number, 0), difficulty), exact, "{number}");
            }
        }
    }

    #[test]
    fn the_difficulty_follows_the_wins() {
        // Within half as many again and three quarters: as it was.
        for wins in [21, 28, 42] {
            assert_eq!(adjust(12, wins, 0, 4), 12);
        }
        assert_eq!(adjust(12, 43, 0, 4), 13);
        assert_eq!(adjust(12, 85, 0, 4), 14);
        assert_eq!(adjust(12, 169, 0, 4), 15);
        assert_eq!(adjust(12, 100_000, 0, 4), 15);
        assert_eq!(adjust(12, 20, 0, 4), 11);
        assert_eq!(adjust(12, 10, 0, 4), 10);
        assert_eq!(adjust(12, 5, 0, 4), 9);
        assert_eq!(adjust(12, 0, 0, 4), 9);
        // A window nobody opened a round in: a bit easier each.
        assert_eq!(adjust(12, 28, 3, 4), 9);
        assert_eq!(adjust(12, 0, 1_000, 4), MIN_DIFFICULTY);
        assert_eq!(adjust(MAX_DIFFICULTY, 100_000, 0, 4), MAX_DIFFICULTY);
        assert_eq!(adjust(MIN_DIFFICULTY, 0, 0, 4), MIN_DIFFICULTY);
    }

    #[test]
    fn no_round_is_easier_than_the_least() {
        // Nobody wins, and nobody opens a round for a long while.
        assert_eq!(adjust(14, 0, 0, 14), 14);
        assert_eq!(adjust(15, 0, 0, 14), 14);
        assert_eq!(adjust(20, 28, 1_000, 14), 14);
        assert_eq!(adjust(12, 0, 0, 11), 11);
        // Above the least the rule is the rule.
        assert_eq!(adjust(14, 43, 0, 14), 15);
        assert_eq!(adjust(20, 0, 0, 14), 17);
        // A least raised past where the rounds are: the next round is at it.
        assert_eq!(adjust(12, 28, 0, 20), 20);
        // And it is a difficulty there is.
        assert_eq!(adjust(12, 0, 1_000, 0), MIN_DIFFICULTY);
        assert_eq!(adjust(12, 0, 0, 200), MAX_DIFFICULTY);
    }

    #[test]
    fn a_round_takes_wins_for_two_windows() {
        assert_eq!(window_of(419), 0);
        assert_eq!(window_of(420), 1);
        assert!(takes(5, 5) && takes(5, 6));
        assert!(!takes(5, 4) && !takes(5, 7));
        assert!(!closed(5, 5) && !closed(5, 6) && closed(5, 7));
    }

    #[test]
    fn a_pot_is_shared_by_weight_and_never_overpaid() {
        assert_eq!(share(340_277, 10_000, 10_000), 340_277);
        assert_eq!(share(340_277, 10_000, 30_000), 113_425);
        assert_eq!(share(340_277, 20_000, 30_000), 226_851);
        assert_eq!(share(u64::MAX, u64::MAX, u64::MAX), u64::MAX);
        assert_eq!(share(340_277, 0, 0), 0);
    }

    #[test]
    fn a_try_is_bound_to_its_round_its_account_and_its_nonce() {
        let ticket = Ticket {
            seed: [1; 32],
            difficulty: 12,
            owner: 77,
        };
        let other_round = Ticket {
            seed: [2; 32],
            ..ticket
        };
        let other_account = Ticket {
            owner: 78,
            ..ticket
        };
        let harder = Ticket {
            difficulty: 13,
            ..ticket
        };
        let input = ticket.input(5);
        for other in [other_round, other_account, harder] {
            assert_ne!(other.input(5), input);
            assert_ne!(other.digest(5, 1, 2), ticket.digest(5, 1, 2));
        }
        assert_ne!(ticket.input(6), input);
        assert_ne!(ticket.digest(6, 1, 2), ticket.digest(5, 1, 2));
        assert_ne!(ticket.digest(5, 1, 3), ticket.digest(5, 1, 2));
        assert_ne!(ticket.digest(5, 2, 2), ticket.digest(5, 1, 2));
        assert_ne!(
            round_seed(&[1; 32], 1, &[2; 32], &[3; 32]),
            round_seed(&[1; 32], 2, &[2; 32], &[3; 32])
        );
    }
}

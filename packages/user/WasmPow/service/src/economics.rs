//! Constant-time reward and difficulty arithmetic. No account scan is needed.

pub const REWARD_UNITS: u64 = 1_000_000; // 100 POW at precision 4.
pub const TARGET_SHARES_PER_BLOCK: u32 = 100;
pub const MIN_DIFFICULTY: u8 = wasm_pow_proof::MIN_DIFFICULTY;
pub const INITIAL_DIFFICULTY: u8 = 6;
pub const MAX_DIFFICULTY: u8 = wasm_pow_proof::MAX_DIFFICULTY;

/// Assigns the next account the difference between two rounded cumulative
/// entitlements. The last eligible claim receives the final remainder.
pub fn payout(total: u64, already_claimed: u64, owner_shares: u64) -> Option<u64> {
    if total == 0 || owner_shares == 0 {
        return None;
    }
    let next = already_claimed.checked_add(owner_shares)?;
    if next > total {
        return None;
    }
    let portion =
        |shares: u64| (u128::from(REWARD_UNITS) * u128::from(shares) / u128::from(total)) as u64;
    Some(portion(next) - portion(already_claimed))
}

/// One bounded step at each 30-second round boundary. Compare accepted
/// shares to the actual number of chain blocks elapsed in that round.
pub fn adjust_difficulty(current: u8, shares: u64, blocks_elapsed: u32) -> u8 {
    let target = u128::from(TARGET_SHARES_PER_BLOCK) * u128::from(blocks_elapsed.max(1));
    let observed = u128::from(shares) * 4;
    if observed > target * 6 {
        current.saturating_add(1).min(MAX_DIFFICULTY)
    } else if observed < target * 3 {
        current.saturating_sub(1).max(MIN_DIFFICULTY)
    } else {
        current.clamp(MIN_DIFFICULTY, MAX_DIFFICULTY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(shares: &[u64]) -> Vec<u64> {
        let total: u64 = shares.iter().sum();
        let mut claimed = 0;
        shares
            .iter()
            .map(|&count| {
                let amount = payout(total, claimed, count).unwrap();
                claimed += count;
                amount
            })
            .collect()
    }

    #[test]
    fn all_claimants_receive_exactly_one_epoch_reward() {
        for shares in [&[1, 1, 1][..], &[1, 2, 7][..], &[9, 1, 3, 13, 74][..]] {
            assert_eq!(settle(shares).iter().sum::<u64>(), REWARD_UNITS);
            let reversed: Vec<_> = shares.iter().copied().rev().collect();
            assert_eq!(settle(&reversed).iter().sum::<u64>(), REWARD_UNITS);
        }
        assert_eq!(settle(&vec![1; 1_001]).iter().sum::<u64>(), REWARD_UNITS);
    }

    #[test]
    fn one_owner_gets_proportional_units_and_last_gets_remainder() {
        assert_eq!(settle(&[1, 2]), vec![333_333, 666_667]);
        assert_eq!(settle(&[2, 1]), vec![666_666, 333_334]);
        assert_eq!(payout(3, 2, 2), None);
        assert_eq!(payout(0, 0, 1), None);
    }

    #[test]
    fn difficulty_uses_actual_block_count_and_remains_bounded() {
        assert_eq!(adjust_difficulty(6, 100, 1), 6);
        assert_eq!(adjust_difficulty(6, 200, 2), 6);
        assert_eq!(adjust_difficulty(6, 151, 1), 7);
        assert_eq!(adjust_difficulty(6, 74, 1), 5);
        assert_eq!(adjust_difficulty(6, 200, 4), 5);
        assert_eq!(adjust_difficulty(7, 75, 1), 7);
        assert_eq!(adjust_difficulty(MIN_DIFFICULTY, 0, 100), MIN_DIFFICULTY);
        assert_eq!(
            adjust_difficulty(MAX_DIFFICULTY, u64::MAX, 1),
            MAX_DIFFICULTY
        );
    }
}

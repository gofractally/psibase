//! Psibase verifies each batch through verify-wsm. The serial action checks
//! one fixed-size conclusion against chain state, credits the batch and
//! compares its winning digest with the current round leader.

#![allow(non_snake_case)]

mod economics;

#[cfg(all(test, target_family = "wasm"))]
mod folder_test;
#[cfg(all(test, target_family = "wasm"))]
mod tests;

pub use economics::{
    INITIAL_DIFFICULTY, MAX_DIFFICULTY, MIN_DIFFICULTY, REWARD_UNITS, TARGET_SHARES_PER_BLOCK,
};

use psibase::{AccountNumber, Checksum256};

pub const ROUND_SECONDS: u64 = 30;
pub const REWARD_EPOCH_SECONDS: u64 = 300;
/// Shift the close (and next open) together. No parent can change once
/// a miner receives the next round's seed.
pub const SETTLEMENT_SECONDS: u64 = 3;

fn round_at(seconds: u64) -> u64 {
    seconds.saturating_sub(SETTLEMENT_SECONDS) / ROUND_SECONDS
}

fn close_time(round: u64) -> u64 {
    (round + 1) * ROUND_SECONDS + SETTLEMENT_SECONDS
}

#[derive(
    Clone,
    Debug,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct ChallengeView {
    pub seed: Checksum256,
    pub parent: Checksum256,
    pub anchor: Checksum256,
    pub powHeight: u64,
    /// The 49-byte ticket starts the verifier proof.
    pub claimData: Vec<u8>,
    pub difficulty: u8,
    pub round: u64,
    pub expiresAt: u64,
    pub active: bool,
    pub rewardEpoch: u64,
    pub targetSharesPerBlock: u32,
    pub token: u32,
    pub ownerSequence: u64,
    pub currentBlock: u32,
}

#[derive(
    Clone,
    Debug,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct RewardView {
    pub epoch: u64,
    pub owner: AccountNumber,
    /// Fixed-point reward weights, 10,000 units per base share.
    pub shares: u64,
    pub totalShares: u64,
    pub closed: bool,
    pub claimed: bool,
    /// The raw token units this account would receive if it claimed now.
    pub claimableUnits: u64,
    pub token: u32,
}

#[derive(
    Clone,
    Debug,
    psio::PsszPack,
    psio::PsszUnpack,
    psio::PsszView,
    psio::ToPsszSchema,
    psio::JsonText,
    psio::Serde,
)]
pub struct Winner {
    pub digest: Checksum256,
    pub owner: AccountNumber,
    pub sequence: u64,
    pub nonce: u64,
}

impl Winner {
    // Compare the raw digest even when reward weights round or cap together.
    fn rank(&self) -> (Checksum256, u64, u64, u64) {
        (self.digest, self.owner.value, self.sequence, self.nonce)
    }
}

#[psibase::service_tables]
pub mod tables {
    use super::Winner;
    use psibase::{AccountNumber, Checksum256};

    #[table(name = "StateTable", index = 0)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct State {
        pub token: u32,
        pub round: u64,
        pub seed: Checksum256,
        pub difficulty: u8,
        pub roundStartBlock: u32,
        pub roundShares: u64,
        pub anchor: Checksum256,
        pub parent: Checksum256,
        pub height: u64,
        pub leader: Option<Winner>,
        pub programHash: Checksum256,
    }
    impl State {
        #[primary_key]
        fn pk(&self) {}
    }

    #[table(name = "SequenceTable", index = 1)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Sequence {
        #[primary_key]
        pub owner: AccountNumber,
        pub next: u64,
    }

    #[table(name = "RewardEpochTable", index = 2)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct RewardEpoch {
        #[primary_key]
        pub epoch: u64,
        pub totalShares: u64,
        pub claimedShares: u64,
        pub paidUnits: u64,
    }

    #[table(name = "OwnerSharesTable", index = 3)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct OwnerShares {
        pub epoch: u64,
        pub owner: AccountNumber,
        pub shares: u64,
        pub claimed: bool,
    }
    impl OwnerShares {
        #[primary_key]
        fn pk(&self) -> (u64, AccountNumber) {
            (self.epoch, self.owner)
        }
    }
    /// Retain enough to replay the winning share without old proof blobs.
    /// The block id is winner.digest. Height is a lookup index.
    #[table(name = "PowBlockTable", index = 4)]
    #[derive(
        Clone,
        Debug,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct PowBlock {
        #[primary_key]
        pub height: u64,
        pub round: u64,
        pub chainId: Checksum256,
        pub anchor: Checksum256,
        pub parent: Checksum256,
        pub seed: Checksum256,
        pub difficulty: u8,
        pub winner: Winner,
    }
}

impl tables::PowBlock {
    pub fn ticket(&self) -> [u8; wasm_pow_proof::CLAIM_LEN] {
        wasm_pow_proof::encode_claim(&wasm_pow_proof::ClaimData {
            seed: self.seed,
            difficulty: self.difficulty,
            owner: self.winner.owner,
            sequence: self.winner.sequence,
        })
    }
}

#[psibase::service(name = "wasmpow", tables = "tables")]
pub mod service {
    use super::*;
    use crate::economics::{adjust_difficulty, payout};
    use crate::tables::*;
    use psibase::services::token_types::{Precision, Quantity};
    use psibase::services::tokens::{Address, Wrapper as Tokens};
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;
    use wasm_pow_proof::{
        computation_claim, encode_claim, parse_summary, round_seed, ClaimData, VERIFY_WASM_POW,
    };

    struct Clock {
        seconds: u64,
        block: u32,
        chain: Checksum256,
        head: Checksum256,
    }

    fn require(ok: bool, message: &str) {
        if !ok {
            abort_message(message);
        }
    }

    fn clock() -> Clock {
        let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
        let status = kv_get::<StatusRow, _>(&native, &status_key())
            .unwrap()
            .unwrap();
        let seconds = status.current.time.floor::<psio::time::Seconds>().ticks();
        require(seconds >= 0, "chain time is before the Unix epoch");
        Clock {
            seconds: seconds as u64,
            block: status.current.blockNum,
            chain: status.chainId,
            head: status.head.map_or([0; 32], |head| head.blockId),
        }
    }

    fn state() -> State {
        StateTable::read()
            .get_index_pk()
            .get(&())
            .unwrap_or_else(|| abort_message("wasmpow has not been initialized"))
    }

    fn sequence(owner: AccountNumber) -> u64 {
        SequenceTable::read()
            .get_index_pk()
            .get(&owner)
            .map_or(0, |row| row.next)
    }

    fn epoch_end(epoch: u64) -> u64 {
        epoch.saturating_add(1).saturating_mul(REWARD_EPOCH_SECONDS)
    }

    fn is_closed(epoch: u64, seconds: u64) -> bool {
        seconds >= epoch_end(epoch).saturating_add(SETTLEMENT_SECONDS)
    }

    fn advance(mut saved: State, now: &Clock) -> State {
        let next_round = round_at(now.seconds);
        if saved.programHash != [0; 32] && next_round <= saved.round {
            return saved;
        }
        let elapsed_rounds = next_round - saved.round;
        let actual_blocks = now.block.saturating_sub(saved.roundStartBlock).max(1);
        let mut difficulty = if elapsed_rounds == 0 {
            saved.difficulty
        } else {
            adjust_difficulty(saved.difficulty, saved.roundShares, actual_blocks)
        };
        if elapsed_rounds > 1 {
            let empty_rounds = (elapsed_rounds - 1).min(u64::from(u8::MAX)) as u8;
            difficulty = difficulty.saturating_sub(empty_rounds).max(MIN_DIFFICULTY);
        }
        if let Some(winner) = saved.leader.take() {
            saved.height = saved.height.checked_add(1).expect("POW height exhausted");
            let block = PowBlock {
                height: saved.height,
                round: saved.round,
                chainId: now.chain,
                anchor: saved.anchor,
                parent: saved.parent,
                seed: saved.seed,
                difficulty: saved.difficulty,
                winner,
            };
            PowBlockTable::new().put(&block).unwrap();
            saved.parent = block.winner.digest;
            Wrapper::emit().history().blockSealed(
                block.height,
                block.round,
                block.parent,
                block.winner.digest,
                block.winner.owner,
            );
        }
        saved.round = next_round;
        saved.anchor = now.head;
        saved.seed = round_seed(&now.chain, &saved.anchor, next_round, &saved.parent);
        saved.difficulty = difficulty;
        saved.roundStartBlock = now.block;
        saved.roundShares = 0;
        // Only this digest is persisted. An ordinary tick cannot change code.
        saved.programHash = sha256(&wasm_pow_proof::program(&saved.seed));
        StateTable::new().put(&saved).unwrap();
        Wrapper::emit().history().roundOpened(
            saved.round,
            saved.seed,
            saved.difficulty,
            saved.token,
        );
        saved
    }

    fn view(saved: &State, now: &Clock, owner: AccountNumber) -> ChallengeView {
        let expires = close_time(saved.round);
        let claim = ClaimData {
            seed: saved.seed,
            difficulty: saved.difficulty,
            owner,
            sequence: sequence(owner),
        };
        ChallengeView {
            seed: saved.seed,
            parent: saved.parent,
            anchor: saved.anchor,
            powHeight: saved.height,
            claimData: encode_claim(&claim).to_vec(),
            difficulty: saved.difficulty,
            round: saved.round,
            expiresAt: expires,
            active: saved.programHash != [0; 32] && now.seconds < expires,
            rewardEpoch: saved.round / (REWARD_EPOCH_SECONDS / ROUND_SECONDS),
            targetSharesPerBlock: TARGET_SHARES_PER_BLOCK,
            token: saved.token,
            ownerSequence: claim.sequence,
            currentBlock: now.block,
        }
    }

    /// Creates `wasmpow.POW` as this service's token, with four decimals.
    /// Minting happens only as closed-epoch rewards are pulled.
    #[action]
    fn init() -> u32 {
        require(
            get_sender() == get_service(),
            "only wasmpow initializes itself",
        );
        initialize()
    }

    fn initialize() -> u32 {
        require(
            StateTable::read().get_index_pk().get(&()).is_none(),
            "wasmpow is already initialized",
        );
        let now = clock();
        let token = Tokens::call().createNamed(
            Precision::new(4).unwrap(),
            Quantity::new(u64::MAX),
            // Holders' balances cannot be recalled, frozen, or cancelled.
            7,
            0,
            String::new(),
            "POW".into(),
        );
        let round = round_at(now.seconds);
        let saved = State {
            token,
            round,
            seed: round_seed(&now.chain, &now.head, round, &[0; 32]),
            difficulty: INITIAL_DIFFICULTY,
            roundStartBlock: now.block,
            roundShares: 0,
            anchor: now.head,
            parent: [0; 32],
            height: 0,
            leader: None,
            programHash: [0; 32],
        };
        StateTable::new().put(&saved).unwrap();
        token
    }

    /// A read-only challenge. If `active` is false, call permissionless
    /// `tick` and re-read before mining.
    #[action]
    fn challenge(owner: AccountNumber) -> Option<ChallengeView> {
        let saved = StateTable::read().get_index_pk().get(&())?;
        Some(view(&saved, &clock(), owner))
    }

    #[action]
    fn powBlock(height: u64) -> Option<PowBlock> {
        PowBlockTable::read().get_index_pk().get(&height)
    }

    #[action]
    fn powHead() -> Option<PowBlock> {
        let height = StateTable::read().get_index_pk().get(&())?.height;
        PowBlockTable::read().get_index_pk().get(&height)
    }

    /// Seal the last nonempty round, then publish its child challenge.
    #[action]
    fn tick() -> u64 {
        // A Files deployment has no package postinstall. The app always
        // owns its fixed token, regardless of who first requests a ticket.
        if StateTable::read().get_index_pk().get(&()).is_none() {
            initialize();
        }
        let saved = advance(state(), &clock());
        saved.round
    }

    /// Accepts one batch for the sender. The node has already verified the
    /// distinct nonces and total weight against the ticket; this action enforces its chain seed,
    /// difficulty, owner and one-use sequence.
    #[action]
    fn submit(bestDigest: Checksum256, summary: [u8; 13], inputHash: Checksum256) -> u64 {
        let sender = get_sender();
        let trx = Transact::call().getTransaction();
        let matching_actions = trx
            .actions
            .iter()
            .filter(|action| {
                action.service == Wrapper::SERVICE && action.method == MethodNumber::from("submit")
            })
            .collect::<Vec<_>>();
        require(
            matching_actions.len() == 1 && matching_actions[0].sender == sender,
            "a proof transaction must contain exactly one top-level wasmpow.submit from its owner",
        );
        let matching_claims = trx
            .claims
            .iter()
            .filter(|claim| claim.service == VERIFY_WASM_POW)
            .collect::<Vec<_>>();
        require(
            matching_claims.len() == 1,
            "a share requires exactly one verify-wsm claim",
        );
        let raw = &matching_claims[0].rawData;
        let (count, weight, best_nonce) =
            parse_summary(&summary).unwrap_or_else(|reason| abort_message(reason));
        let next = sequence(sender);
        let now = clock();
        let mut saved = state();
        require(
            saved.programHash != [0; 32] && saved.round == round_at(now.seconds),
            "expired work ticket, tick first",
        );
        let ticket = ClaimData {
            seed: saved.seed,
            difficulty: saved.difficulty,
            owner: sender,
            sequence: next,
        };
        let expected = computation_claim(
            &saved.programHash,
            &inputHash,
            &ticket,
            &summary,
            &bestDigest,
        );
        require(
            raw[..] == expected,
            "batch does not match the active ticket and winning digest",
        );
        let winner = Winner {
            digest: bestDigest,
            owner: sender,
            sequence: next,
            nonce: best_nonce,
        };
        if saved
            .leader
            .as_ref()
            .is_none_or(|prior| winner.rank() < prior.rank())
        {
            saved.leader = Some(winner);
        }
        let round = saved.round;
        let epoch_number = round / (REWARD_EPOCH_SECONDS / ROUND_SECONDS);

        let epochs = RewardEpochTable::new();
        let mut epoch = epochs
            .get_index_pk()
            .get(&epoch_number)
            .unwrap_or(RewardEpoch {
                epoch: epoch_number,
                totalShares: 0,
                claimedShares: 0,
                paidUnits: 0,
            });
        epoch.totalShares = epoch
            .totalShares
            .checked_add(weight)
            .unwrap_or_else(|| abort_message("too many shares in reward epoch"));
        epochs.put(&epoch).unwrap();

        let owners = OwnerSharesTable::new();
        let mut owner = owners
            .get_index_pk()
            .get(&(epoch_number, sender))
            .unwrap_or(OwnerShares {
                epoch: epoch_number,
                owner: sender,
                shares: 0,
                claimed: false,
            });
        require(
            !owner.claimed,
            "an account cannot add a share after claiming its epoch reward",
        );
        owner.shares = owner
            .shares
            .checked_add(weight)
            .unwrap_or_else(|| abort_message("too many account shares in reward epoch"));
        owners.put(&owner).unwrap();

        SequenceTable::new()
            .put(&Sequence {
                owner: sender,
                next: next
                    .checked_add(1)
                    .unwrap_or_else(|| abort_message("work ticket sequence exhausted")),
            })
            .unwrap();
        // Count each verified nonce once, independent of reward weight.
        saved.roundShares = saved
            .roundShares
            .checked_add(count as u64)
            .unwrap_or_else(|| abort_message("too many round shares"));
        StateTable::new().put(&saved).unwrap();
        Wrapper::emit().history().shareAccepted(
            epoch_number,
            round,
            sender,
            next,
            count as u8,
            weight,
        );
        epoch_number
    }

    /// The sender pulls its share of a closed 300-second epoch, once. The
    /// cumulative rule allocates the final rounding remainder to the last
    /// claimant, making all claims sum to exactly 100 POW.
    #[action]
    fn claim(epoch: u64) -> u64 {
        let sender = get_sender();
        let now = clock();
        require(
            is_closed(epoch, now.seconds),
            "the reward epoch is still open",
        );
        let epochs = RewardEpochTable::new();
        let mut reward = epochs
            .get_index_pk()
            .get(&epoch)
            .unwrap_or_else(|| abort_message("no shares in that reward epoch"));
        let owners = OwnerSharesTable::new();
        let mut owner = owners
            .get_index_pk()
            .get(&(epoch, sender))
            .unwrap_or_else(|| abort_message("the sender has no shares in that reward epoch"));
        require(!owner.claimed, "the sender has already claimed this reward");
        let amount = payout(reward.totalShares, reward.claimedShares, owner.shares)
            .unwrap_or_else(|| abort_message("reward accounting is inconsistent"));
        let token = state().token;
        reward.claimedShares = reward
            .claimedShares
            .checked_add(owner.shares)
            .unwrap_or_else(|| abort_message("reward accounting overflow"));
        reward.paidUnits = reward
            .paidUnits
            .checked_add(amount)
            .unwrap_or_else(|| abort_message("reward accounting overflow"));
        require(
            reward.paidUnits <= REWARD_UNITS,
            "reward exceeds epoch allocation",
        );
        owner.claimed = true;
        // Persist the once-only effects before Tokens callbacks. Any failed
        // mint or transfer rolls the whole transaction back atomically.
        epochs.put(&reward).unwrap();
        owners.put(&owner).unwrap();
        if amount > 0 {
            Tokens::call().mint(token, Quantity::new(amount), "wasmpow reward".into());
            Tokens::call().transfer(
                token,
                Address::own(get_service()),
                Address::own(sender),
                Quantity::new(amount),
                "wasmpow reward".into(),
                Vec::new(),
                0,
                0,
            );
        }
        Wrapper::emit()
            .history()
            .rewardClaimed(epoch, sender, owner.shares, amount, token);
        amount
    }

    /// The claimant's closed-epoch status and present payout entitlement.
    #[action]
    fn reward(owner: AccountNumber, epoch: u64) -> Option<RewardView> {
        let row = OwnerSharesTable::read()
            .get_index_pk()
            .get(&(epoch, owner))?;
        let reward = RewardEpochTable::read().get_index_pk().get(&epoch)?;
        let closed = is_closed(epoch, clock().seconds);
        let claimable = if closed && !row.claimed {
            payout(reward.totalShares, reward.claimedShares, row.shares).unwrap_or(0)
        } else {
            0
        };
        Some(RewardView {
            epoch,
            owner,
            shares: row.shares,
            totalShares: reward.totalShares,
            closed,
            claimed: row.claimed,
            claimableUnits: claimable,
            token: state().token,
        })
    }

    #[event(history)]
    pub fn blockSealed(
        height: u64,
        round: u64,
        parent: Checksum256,
        digest: Checksum256,
        owner: AccountNumber,
    ) {
    }

    #[event(history)]
    pub fn roundOpened(round: u64, seed: Checksum256, difficulty: u8, token: u32) {}

    #[event(history)]
    pub fn shareAccepted(
        epoch: u64,
        round: u64,
        owner: AccountNumber,
        sequence: u64,
        count: u8,
        weight: u64,
    ) {
    }

    #[event(history)]
    pub fn rewardClaimed(epoch: u64, owner: AccountNumber, shares: u64, units: u64, token: u32) {}
}

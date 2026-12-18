//! The mining service (gofractally/psibase#2506; the design book's
//! psi.md, "Merged mining"). The rules of a proof, the target and the
//! windows are in `mining-core`; this is their binding to the chain: the
//! tables, the recent blocks, the payment through the token service.
//!
//! INTERIM FUNDING. The service that would issue a window's pot (`psi`)
//! does not exist. A pot is paid FROM THIS SERVICE'S OWN BALANCE of the
//! token it was told (`setPot`); nothing is minted.
//!
//! WHAT A PROOF EARNS IS KEPT HERE UNTIL IT IS CLAIMED
//! (gofractally/psibase#2550). A proof's share is known when its window
//! can take no more proofs; `credit` then adds it to ONE amount the
//! service keeps for the account (`Earned`), and moves no token. `claim`
//! pays the whole of that amount to the account in ONE transfer and
//! deletes the row. WHAT IS EARNED AND NOT CLAIMED NEVER EXCEEDS WHAT THE
//! SERVICE HOLDS: the total is kept a token (`Owed`), and a share the
//! balance does not cover beside it is not credited: the action is
//! refused, the proof stays, and the same action credits it once the
//! balance is there.
//!
//! WHAT IS STORED. One row of rules and of where the windows have got
//! to; a row a window while its target is still needed or a proof of it
//! is not credited; a row a proof until it is credited; a row an account
//! while it has something earned and not claimed; a row a token while
//! anything of it is earned and not claimed. Crediting a proof deletes
//! its row; a claim deletes the account's. Nothing is kept of a window
//! that had no proof beyond the two newest. History is the events.
#![allow(non_snake_case)]

pub mod chain;
#[cfg(test)]
mod tests;

/// THE BITCOIN RELAY'S READS, as `hashShare` calls them: a mirror written
/// by hand (`mining_core::btcrelay`). Mining must build and deploy where
/// the relay is not installed, so it does not depend on the relay's
/// crate; it calls the relay only after finding its code on the chain.
pub use mining_core::btcrelay;

#[psibase::service_tables]
pub mod tables {
    use mining_core::{Hash, Target};
    use psibase::AccountNumber;

    /// THE RULES, set once (`start`), with the pot (`setPot`) and the
    /// newest window that has a row.
    #[table(name = "StateTable", index = 0)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct State {
        /// Blocks in a window.
        pub windowBlocks: u32,
        /// The freshness limit, in blocks.
        pub freshness: u32,
        /// The blocks one proof is wanted in.
        pub proofBlocks: u32,
        /// The easiest the target ever is.
        pub easiest: Target,
        /// The number that gives this chain's place in a pool's tree of
        /// auxiliary chains.
        pub chainNumber: u32,
        /// The token a window opened from now on is paid in, and how much
        /// of it the window's proofs share.
        pub token: u32,
        pub pot: u64,
        /// The window mining started in.
        pub first: u32,
        /// How many windows behind the newest keep their row, for
        /// `hashRate`.
        pub keep: u32,
        /// The newest window that has a row. The one before it has one
        /// too, unless mining started in this one.
        pub window: u32,
        /// Every window below this has no row, or one that only waits
        /// for a proof of it to be paid.
        pub pruned: u32,
    }
    impl State {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A WINDOW: its target and its proofs, which is all that is kept of
    /// the hash rate (psi.md PS-R10). Written when the window opens and at
    /// each of its proofs (the count: no other counter is kept). Deleted
    /// when it is more than `keep` windows behind the newest and no proof
    /// of it is not credited. A window that no action was sent in never has a
    /// row: it had no proof.
    #[table(name = "WindowTable", index = 1)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Window {
        #[primary_key]
        pub window: u32,
        pub target: Target,
        /// Fixed when the window opened.
        pub token: u32,
        pub pot: u64,
        /// The proofs accepted.
        pub count: u32,
        /// Of them, credited to their accounts (`credit`).
        pub paid: u32,
    }

    /// THE BLOCK IDS A PROOF MAY COMMIT TO: ids this service saw as the
    /// chain's newest block, oldest first, at most 9 (288 bytes), none
    /// older than the freshness limit. See `chain::recent_block` for why
    /// the service keeps them itself.
    #[table(name = "NotedTable", index = 3)]
    #[derive(
        Debug,
        Clone,
        Default,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Noted {
        pub ids: Vec<Hash>,
    }
    impl Noted {
        #[primary_key]
        fn pk(&self) {}
    }

    /// A PROOF NOT YET CREDITED: the header's hash (as the hash function
    /// gives it), which is what is paid for once.
    #[table(name = "ProofTable", index = 2)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct ProofRow {
        #[primary_key]
        pub header: Hash,
        pub window: u32,
        pub account: AccountNumber,
    }

    /// WHAT AN ACCOUNT HAS EARNED AND NOT CLAIMED: one row an account,
    /// one amount, which `credit` adds each of its proofs' shares to and
    /// `claim` pays whole. There is no row for an account with nothing to
    /// claim: `claim` deletes it.
    #[table(name = "EarnedTable", index = 4)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Earned {
        #[primary_key]
        pub account: AccountNumber,
        /// The token it is in: the token of the windows it was earned in.
        pub token: u32,
        /// In the token's smallest units. Never 0.
        pub amount: u64,
    }

    /// THE SUM OF EVERY ACCOUNT'S `Earned` IN ONE TOKEN: what the service
    /// owes of it. `credit` holds it to the service's balance of the
    /// token. One row a token (a network has one), none at 0.
    #[table(name = "OwedTable", index = 5)]
    #[derive(
        Debug,
        Clone,
        PartialEq,
        Eq,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct Owed {
        #[primary_key]
        pub token: u32,
        pub amount: u64,
    }
}

#[psibase::service(
    name = "mining",
    tables = "tables",
    ui_events = "mining_core::ui::MiningUi"
)]
pub mod service {
    use crate::chain;
    use crate::tables::*;
    use mining_core::ui::MiningUi;
    use mining_core::{check as check_proof, commitment, Hash, Proof, Rules, Target};
    use psibase::services::tokens::{Address, Wrapper as Tokens};
    use psibase::*;

    fn require(holds: bool, otherwise: &str) {
        if !holds {
            abort_message(otherwise);
        }
    }

    fn state() -> State {
        match StateTable::read().get_index_pk().get(&()) {
            Some(state) => state,
            None => abort_message("mining has not been started"),
        }
    }

    /// The service's own authority starts mining, in the window of the
    /// block being made, at `target`. `windowBlocks` IS SET ONCE: windows
    /// are counted in it from block 0. A proof's hash is forgotten when
    /// its window is paid, which is safe only while the freshness limit
    /// does not grow unguarded: nothing changes it but `startFaucet`,
    /// which says how it does.
    ///
    /// `freshness`: at most a window. `proofBlocks`: the blocks one
    /// proof is wanted in. `easiest`: the target is never above it.
    /// `chainNumber`: this chain's number among a pool's auxiliary chains.
    /// `keep`: how many windows behind the newest stay readable by
    /// `hashRate`, 2 to 4096.
    #[action]
    fn start(
        windowBlocks: u32,
        freshness: u32,
        proofBlocks: u32,
        target: Target,
        easiest: Target,
        chainNumber: u32,
        keep: u32,
    ) {
        require(
            get_sender() == get_service(),
            "only the service's own account starts mining",
        );
        require(
            StateTable::new().get_index_pk().get(&()).is_none(),
            "mining has been started",
        );
        begin(
            windowBlocks,
            freshness,
            proofBlocks,
            target,
            easiest,
            chainNumber,
            keep,
        );
    }

    /// Writes the rules and opens the first window: mining has not been
    /// started (the caller checked).
    fn begin(
        windowBlocks: u32,
        freshness: u32,
        proofBlocks: u32,
        target: Target,
        easiest: Target,
        chainNumber: u32,
        keep: u32,
    ) {
        let table = StateTable::new();
        let rules = Rules {
            window_blocks: windowBlocks,
            freshness,
            proof_blocks: proofBlocks,
            easiest,
        };
        require(
            rules.valid()
                && target != [0u8; 32]
                && target <= easiest
                && (2..=mining_core::MAX_KEEP).contains(&keep),
            "rules that cannot be kept",
        );
        let window = rules.window_of(chain::now().block);
        table
            .put(&State {
                windowBlocks,
                freshness,
                proofBlocks,
                easiest,
                chainNumber,
                token: 0,
                pot: 0,
                first: window,
                keep,
                window,
                pruned: window,
            })
            .unwrap();
        WindowTable::new()
            .put(&Window {
                window,
                target,
                token: 0,
                pot: 0,
                count: 0,
                paid: 0,
            })
            .unwrap();
        Wrapper::emit().history().opened(window, target, 0, 0);
    }

    /// STARTS MINING AS A FAUCET OF THE NETWORK'S TOKEN, where that can be
    /// done and has not been: what this package's own install scripts
    /// send, as the service's account. The rules are `start`'s; `pot` is
    /// what a window pays, in the smallest units of THE TOKEN THE NETWORK
    /// BILLS IN (the resource service's), which is asked for here: a script
    /// cannot know its number, which is another chain's on another chain.
    /// The service's account accepts that token and lets payments land in
    /// its balance, so that whoever funds the pot does it with an
    /// ordinary transfer.
    ///
    /// NOTHING IS DONE AND THE ANSWER IS FALSE, with no error, where the
    /// network bills in no token yet and mining has not been started, or
    /// where mining runs by these rules already. So it is safe to send
    /// again. True: mining was started by this call, or its rules were
    /// changed by it. Rules that cannot be kept are refused, as `start`
    /// refuses them.
    ///
    /// THE RULES OF A FAUCET ARE ITS PACKAGE'S, AND AN UPGRADE CHANGES
    /// THEM: installing the package again sends its scripts again, and
    /// where mining has been started this action brings `freshness`,
    /// `proofBlocks` and `easiest` to what it is given, at once. Proofs
    /// taken before are paid as they were to be: a proof's window and its
    /// share are its row's and its window's row's, which are not touched.
    /// NOT CHANGED by it: the pot (the operator's, `setPot`), the target
    /// (it moves by itself), `chainNumber` and `keep`. And NOT `windowBlocks`:
    /// windows are counted in it from block 0, so another length would
    /// give every window another number; a call that names another is
    /// REFUSED, so that an upgrade that wants it stops and says so.
    ///
    /// Why a longer freshness is safe here, although a proof's hash is
    /// forgotten when its window is paid: before the limit changes, every
    /// noted block past the OLD limit is forgotten (`chain::forget_stale`).
    /// A block that stays is within the old limit, so its window could
    /// not yet be paid under it: no header already paid for can be sent
    /// again for a block that became fresh a second time.
    ///
    /// The pot is paid from the service's own balance, which this does
    /// not fill: until somebody pays the service, a window's payments
    /// are refused (`credit`) and its proofs wait. The window open at this moment
    /// pays nothing, as after `start` and `setPot`.
    #[action]
    fn startFaucet(
        windowBlocks: u32,
        freshness: u32,
        proofBlocks: u32,
        target: Target,
        easiest: Target,
        chainNumber: u32,
        keep: u32,
        pot: u64,
    ) -> bool {
        use psibase::services::tokens::STATE_ACCEPT;
        use psibase::services::virtual_server::Wrapper as VirtualServer;
        require(
            get_sender() == get_service(),
            "only the service's own account starts mining",
        );
        if let Some(state) = StateTable::new().get_index_pk().get(&()) {
            return new_rules(state, windowBlocks, freshness, proofBlocks, easiest);
        }
        let Some(token) = VirtualServer::call().get_billing_token() else {
            return false;
        };
        Tokens::call().accept(token);
        Tokens::call().setState(token, STATE_ACCEPT);
        begin(
            windowBlocks,
            freshness,
            proofBlocks,
            target,
            easiest,
            chainNumber,
            keep,
        );
        let mut state = state();
        state.token = token;
        state.pot = pot;
        StateTable::new().put(&state).unwrap();
        Wrapper::emit().history().potSet(token, pot);
        true
    }

    /// `startFaucet` where mining has been started: the rules an upgrade
    /// may change. Whether anything was changed.
    fn new_rules(
        state: State,
        windowBlocks: u32,
        freshness: u32,
        proofBlocks: u32,
        easiest: Target,
    ) -> bool {
        require(
            windowBlocks == state.windowBlocks,
            "the length of a window is set once: windows are counted in it from block 0",
        );
        let rules = Rules {
            window_blocks: windowBlocks,
            freshness,
            proof_blocks: proofBlocks,
            easiest,
        };
        require(rules.valid(), "rules that cannot be kept");
        if state.freshness == freshness
            && state.proofBlocks == proofBlocks
            && state.easiest == easiest
        {
            return false;
        }
        // The windows are brought up to this block, and the noted blocks
        // cut to the limit, by the rules in force until now.
        let old = chain::rules(&state);
        let now = chain::now();
        let mut state = chain::advance(state, &old, now.block);
        chain::forget_stale(&now, &old);
        state.freshness = freshness;
        state.proofBlocks = proofBlocks;
        state.easiest = easiest;
        StateTable::new().put(&state).unwrap();
        true
    }

    /// The service's own authority sets what a window opened from now on
    /// pays: `pot` of `token`, shared by the window's proofs. A pot of 0
    /// pays nothing. Windows already open keep theirs.
    #[action]
    fn setPot(token: u32, pot: u64) {
        require(
            get_sender() == get_service(),
            "only the service's own account sets the pot",
        );
        let mut state = state();
        state.token = token;
        state.pot = pot;
        StateTable::new().put(&state).unwrap();
        Wrapper::emit().history().potSet(token, pot);
    }

    /// A PROOF: work on a header that commits to `blockId`, a recent
    /// block of this chain, for `account`. Anyone sends it; `account` is
    /// credited. The proof joins the window of the committed block.
    ///
    /// Checked, in this order: the sizes (`mining_core`'s bounds); that
    /// `blockId` is a block of this chain within the freshness limit
    /// (`chain::recent_block`: one this service noted, see `note`); that `account` exists; that the header
    /// carries `sha256(chain id ‖ blockId ‖ account)` in the way the
    /// proof's form says, and that its double SHA-256 is at most the
    /// target of that window (`mining_core::check`); that the header has
    /// not been paid for.
    ///
    /// Answers the header's hash.
    #[action]
    fn submit(proof: Proof, blockId: Hash, account: AccountNumber) -> Hash {
        let state = state();
        let rules = chain::rules(&state);
        let now = chain::now();
        chain::note(&now, &rules);
        let block = match chain::recent_block(&now, &blockId) {
            Some(block) if rules.fresh(block, now.block) => block,
            _ => abort_message(
                "the block id is not a block of this chain within the freshness limit",
            ),
        };
        require(
            psibase::services::accounts::Wrapper::call().exists(account),
            "the account does not exist",
        );
        let state = chain::advance(state, &rules, now.block);
        let table = WindowTable::new();
        let Some(mut window) = table.get_index_pk().get(&rules.window_of(block)) else {
            abort_message("mining had not started in that block's window");
        };
        let header = match check_proof(
            &proof,
            &commitment(&now.chain_id, &blockId, account.value),
            state.chainNumber,
            &window.target,
        ) {
            Ok(hash) => hash,
            Err(refusal) => abort_message(refusal.message()),
        };
        let proofs = ProofTable::new();
        require(
            proofs.get_index_pk().get(&header).is_none(),
            "that header has been paid for",
        );
        proofs
            .put(&ProofRow {
                header,
                window: window.window,
                account,
            })
            .unwrap();
        window.count += 1;
        table.put(&window).unwrap();
        Wrapper::emit()
            .history()
            .proved(window.window, blockId, header, account);
        header
    }

    /// NOTES THE CHAIN'S NEWEST BLOCK as one a proof may commit to, if
    /// the newest noted is at least an eighth of the freshness limit
    /// older; else does nothing. Anyone sends it: whoever wants work to
    /// commit to and finds the newest noted block getting old (the
    /// query's `noteDue`). `submit` notes too, so while proofs arrive
    /// nobody needs to.
    #[action]
    fn note() {
        let state = state();
        chain::note(&chain::now(), &chain::rules(&state));
    }

    /// CREDITS ONE PROOF its share of its window's pot: the pot divided
    /// by the window's proofs, rounded down (what the division leaves
    /// stays in the service's balance). Anyone sends it, once the window
    /// can receive no more proofs. The share is ADDED TO WHAT THE PROOF'S
    /// ACCOUNT HAS EARNED (`Earned`: one row an account); no token moves.
    /// The proof's row is deleted, and the window's when it was the last.
    /// The account is told its new amount (the UI event `Earned`).
    ///
    /// REFUSED, and the proof stays to be credited later by the same
    /// action: where the service's balance of the token does not cover
    /// the share beside all that is earned and not claimed (so what is
    /// earned can always be claimed); and where the account still has an
    /// amount in ANOTHER token to claim (the pot's token was changed: it
    /// claims, and the proof is credited then). One action a proof, so
    /// that either holds up nobody's share but that account's.
    #[action]
    fn credit(header: Hash) {
        let state = state();
        let rules = chain::rules(&state);
        let now = chain::now();
        let proofs = ProofTable::new();
        let Some(proof) = proofs.get_index_pk().get(&header) else {
            abort_message("no such proof waits to be credited");
        };
        require(
            rules.closed(proof.window, now.block),
            "the window can still receive proofs",
        );
        let state = chain::advance(state, &rules, now.block);
        let table = WindowTable::new();
        let mut window = table.get_index_pk().get(&proof.window).unwrap();
        let share = window.pot / u64::from(window.count);
        if share > 0 {
            let earned = EarnedTable::new();
            let mut row = earned.get_index_pk().get(&proof.account).unwrap_or(Earned {
                account: proof.account,
                token: window.token,
                amount: 0,
            });
            require(
                row.token == window.token,
                "the account has an amount in another token to claim first",
            );
            let owed = OwedTable::new();
            let mut total = owed.get_index_pk().get(&window.token).unwrap_or(Owed {
                token: window.token,
                amount: 0,
            });
            let holds = Tokens::call().getBalance(window.token, get_service()).value;
            total.amount = match total.amount.checked_add(share) {
                Some(sum) if sum <= holds => sum,
                _ => abort_message(
                    "the pot does not hold this proof's share: it is credited once the pot is filled",
                ),
            };
            row.amount += share;
            owed.put(&total).unwrap();
            earned.put(&row).unwrap();
            MiningUi::Earned {
                account: row.account,
                token: row.token,
                amount: row.amount,
            }
            .emit(&[row.account]);
        }
        proofs.remove(&proof);
        window.paid += 1;
        if window.paid == window.count {
            // The record of the window, for when its row is gone.
            Wrapper::emit().history().settled(
                window.window,
                window.target,
                window.count,
                window.token,
                window.pot,
            );
        }
        if window.paid == window.count && window.window < state.pruned {
            table.remove(&window);
        } else {
            table.put(&window).unwrap();
        }
        Wrapper::emit().history().credited(
            proof.window,
            header,
            proof.account,
            window.token,
            share,
        );
    }

    /// PAYS THE SENDER ALL IT HAS EARNED, IN ONE TRANSFER from the
    /// service's balance to the sender's, and deletes its row. Answers
    /// the amount. Refused where the sender has nothing to claim.
    ///
    /// The transfer is an ordinary one of the token service, with its
    /// rules for what arrives at an account: it lands in the balance of
    /// an account that takes the token in by itself, waits (as ONE
    /// transfer, held by this service) for one that does not, and fails
    /// for one that turns the token away: the claim then fails whole and
    /// the amount stays earned. The account is told that nothing is left
    /// (the UI event `Earned`, amount 0).
    #[action]
    fn claim() -> u64 {
        let account = get_sender();
        let earned = EarnedTable::new();
        let Some(row) = earned.get_index_pk().get(&account) else {
            abort_message("you have nothing earned to claim");
        };
        let owed = OwedTable::new();
        let mut total = owed.get_index_pk().get(&row.token).unwrap();
        total.amount -= row.amount;
        if total.amount == 0 {
            owed.remove(&total);
        } else {
            owed.put(&total).unwrap();
        }
        earned.remove(&row);
        Tokens::call().transfer(
            row.token,
            Address::own(get_service()),
            Address::own(account),
            row.amount.into(),
            Memo::new("mining".into()).unwrap(),
            Vec::new(),
            psibase::services::tokens::TransferFlags::NONE,
            psibase::services::tokens::Terms::NONE,
        );
        // The record of the row, now that it is gone.
        Wrapper::emit()
            .history()
            .claimed(account, row.token, row.amount);
        MiningUi::Earned {
            account,
            token: row.token,
            amount: 0,
        }
        .emit(&[account]);
        row.amount
    }

    /// THE HASH RATE THAT MINED A WINDOW (psi.md PS-R10), for any service
    /// or anyone: see `mining_core::hash_rate` for the figure, its unit
    /// (hashes per block of this chain) and its rounding. `closed` false:
    /// the window can still receive proofs, and the figure is of those so
    /// far.
    ///
    /// NOTHING, never a zero, for a window that is not kept: one before
    /// mining started, one more than `keep` windows behind the window of
    /// the block being made, or one that has not begun.
    #[action]
    fn hashRate(window: u32) -> Option<chain::Rate> {
        let state = state();
        chain::hash_rate(&chain::Rows::read(), &state, chain::now().block, window)
    }

    /// THE PART OF BITCOIN'S HASH POWER THAT MINED A WINDOW (psi.md "The
    /// hash rate as a signal"), in parts per billion, rounded down: see
    /// `mining_core::hash_share` for the figure. Bitcoin's rate is that
    /// of THE TARGET IN THE NEWEST HEADER OF THE BITCOIN RELAY'S SELECTED
    /// CHAIN when this is asked (`btcrelay`'s `findState`, `findAt`):
    /// never a header out of a proof, which nothing checks as bitcoin's.
    /// Bitcoin's target moves once in 2016 of its blocks, so for a window
    /// older than that the figure is against today's bitcoin, not the
    /// window's.
    ///
    /// NOTHING, never a zero: where `hashRate` answers nothing for the
    /// window, where no bitcoin relay is installed on this chain, and
    /// where the relay holds no header.
    #[action]
    fn hashShare(window: u32) -> Option<chain::Share> {
        let state = state();
        let rate = chain::hash_rate(&chain::Rows::read(), &state, chain::now().block, window)?;
        let (height, target) = chain::bitcoin_target()?;
        Some(chain::Share {
            partsPerBillion: mining_core::hash_share(
                &rate.target,
                rate.proofs,
                state.windowBlocks,
                &target,
            ),
            bitcoinHeight: height,
            bitcoinTarget: target,
            proofs: rate.proofs,
            closed: rate.closed,
        })
    }

    /// A window opened: its target and what it pays.
    #[event(history)]
    pub fn opened(window: u32, target: Target, token: u32, pot: u64) {}

    #[event(history)]
    pub fn potSet(token: u32, pot: u64) {}

    /// A proof was accepted: the record of the work bound to `blockId`.
    #[event(history)]
    pub fn proved(window: u32, blockId: Hash, header: Hash, account: AccountNumber) {}

    /// Every proof of a window has been credited: what the window was.
    #[event(history)]
    pub fn settled(window: u32, target: Target, proofs: u32, token: u32, pot: u64) {}

    /// A proof's account was credited `amount` of `token` (0: the pot
    /// was nothing, or less than one unit a proof), and the proof's row
    /// deleted.
    #[event(history)]
    pub fn credited(window: u32, header: Hash, account: AccountNumber, token: u32, amount: u64) {}

    /// An account claimed all it had earned: `amount` of `token` left the
    /// service in one transfer, and the account's row was deleted.
    #[event(history)]
    pub fn claimed(account: AccountNumber, token: u32, amount: u64) {}
}

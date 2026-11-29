//! The token service. The rules are in `tokens2-core`; this is their
//! binding to the chain: tables, calls to other services, and events.
#![allow(non_snake_case)]

pub mod chain;
pub mod tables;

// Recursive: a token's policy, asked about an action, may act on the
// ledger before it answers. The rules ask the policy before they read or
// change anything, and nothing is kept in memory across the call.
#[psibase::service(name = "tokens2", tables = "tables::tables", recursive = true)]
pub mod service {
    use crate::chain::Chain;
    use crate::tables::tables::*;
    use psibase::services::events;
    use psibase::*;
    use tokens2_core::actions::{execute, Action};
    use tokens2_core::events::Source;
    use tokens2_core::ledger::{IconType, Ledger};

    fn run(action: Action) -> Option<u32> {
        let mut chain = Chain::own();
        match execute(&mut chain, get_service().value, get_sender().value, &action) {
            Ok(done) => done,
            Err(error) => abort_message(error.message()),
        }
    }

    /// Declares the indexes of the stored history. Run once at install.
    #[action]
    fn init() {
        let table = SettingsTable::read_write();
        if table.get_index_pk().get(&()).is_none() {
            table.put(&SettingsRow::default()).unwrap();
            let add_index = |method: &str, column: u8| {
                events::Wrapper::call().addIndex(
                    EventDb::HistoryEvent,
                    Wrapper::SERVICE,
                    MethodNumber::from(method),
                    column,
                );
            };
            add_index("activity", 2);
            add_index("activity", 3);
            add_index("tokenLog", 0);
        }
    }

    /// Creates a token owned by the sender and gives its number.
    /// `precision` is the number of decimal places shown, at most 18;
    /// `max_issued` is the most that may ever be minted.
    #[action]
    fn create(precision: u8, max_issued: u64) -> u32 {
        run(Action::Create { precision, max_issued }).unwrap()
    }

    /// The owner makes `amount` new tokens, into its own balance.
    #[action]
    fn mint(token_id: u32, amount: u64, memo: String) {
        run(Action::Mint { token: token_id, amount, memo });
    }

    /// Destroys `amount` of the sender's own tokens.
    #[action]
    fn burn(token_id: u32, amount: u64, memo: String) {
        run(Action::Burn { token: token_id, amount, memo });
    }

    /// The owner destroys `amount` of `from`'s balance. Refused once the
    /// token is unrecallable.
    #[action]
    fn recall(token_id: u32, from: AccountNumber, amount: u64, memo: String) {
        run(Action::Recall { token: token_id, from: from.value, source: Source::Balance, amount, memo });
    }

    /// As `recall`, from what `custodian` holds for `account`.
    #[action]
    fn recallHeld(
        token_id: u32,
        custodian: AccountNumber,
        account: AccountNumber,
        amount: u64,
        memo: String,
    ) {
        run(Action::Recall {
            token: token_id,
            from: custodian.value,
            source: Source::Held(account.value),
            amount,
            memo,
        });
    }

    /// As `recall`, from what `creditor` sent `debitor` and is waiting.
    #[action]
    fn recallPend(
        token_id: u32,
        creditor: AccountNumber,
        debitor: AccountNumber,
        amount: u64,
        memo: String,
    ) {
        run(Action::Recall {
            token: token_id,
            from: creditor.value,
            source: Source::Pending(debitor.value),
            amount,
            memo,
        });
    }

    /// Sends `amount` to `debitor`. It waits to be accepted (`debit`),
    /// taken back (`uncredit`) or sent back (`reject`), unless `debitor`
    /// has asked for credits to arrive directly.
    #[action]
    fn credit(token_id: u32, debitor: AccountNumber, amount: u64, memo: String) {
        run(Action::Credit { token: token_id, to: debitor.value, amount, memo });
    }

    /// Takes back up to `amount` of what the sender sent `debitor` and
    /// is still waiting.
    #[action]
    fn uncredit(token_id: u32, debitor: AccountNumber, amount: u64, memo: String) {
        run(Action::Uncredit { token: token_id, to: debitor.value, amount, memo });
    }

    /// Accepts `amount` of what `creditor` sent the sender.
    #[action]
    fn debit(token_id: u32, creditor: AccountNumber, amount: u64, memo: String) {
        run(Action::Debit { token: token_id, from: creditor.value, amount, memo });
    }

    /// Sends back everything `creditor` sent the sender and is waiting.
    #[action]
    fn reject(token_id: u32, creditor: AccountNumber, memo: String) {
        run(Action::Reject { token: token_id, from: creditor.value, memo });
    }

    /// For a custodian, such as an exchange that takes deposits: sets
    /// `amount` of the sender's own balance aside as held for `account`.
    /// What a custodian owes each depositor is then a balance kept here,
    /// not a number in the custodian's own tables: the amounts cannot add
    /// up to more than it holds, and it must say whose funds it is using
    /// each time it moves any. The sender keeps control of what it holds;
    /// `account` can see it and has no authority over it.
    #[action]
    fn hold(token_id: u32, account: AccountNumber, amount: u64) {
        run(Action::Hold { token: token_id, account: account.value, amount });
    }

    /// Takes `amount` of what the sender holds for `account` back into
    /// the sender's own balance, to send it on (a withdrawal) or because
    /// it was spent.
    #[action]
    fn release(token_id: u32, account: AccountNumber, amount: u64) {
        run(Action::Release { token: token_id, account: account.value, amount });
    }

    /// One of the sender's settings for every token, by bit number:
    /// 1 emptied balances keep their row. (0, credits arrive directly,
    /// can only be set for one token: see `setBalConf`.)
    #[action]
    fn setUserConf(index: u8, enabled: bool) {
        run(Action::SetUserConf { index, enabled });
    }

    /// The sender's settings for one token, by bit number: 0 credits of
    /// this token arrive directly instead of waiting to be accepted;
    /// 1 an emptied balance keeps its row. Accepting a token is agreeing
    /// to its terms, so accepting automatically is said token by token.
    #[action]
    fn setBalConf(token_id: u32, index: u8, enabled: bool) {
        run(Action::SetBalConf { token: token_id, index, enabled });
    }

    /// Removes the sender's settings for one token.
    #[action]
    fn delBalConf(token_id: u32) {
        run(Action::DelBalConf { token: token_id });
    }

    /// One of a token's settings, by bit number. Owner only. 0 only the
    /// owner may credit it; 1 unrecallable; 2 policy locked. The last two
    /// cannot be turned off.
    #[action]
    fn setTokenConf(token_id: u32, index: u8, enabled: bool) {
        run(Action::SetTokenConf { token: token_id, index, enabled });
    }

    /// Makes a file already stored in `sites` the token's icon, by its
    /// hash. `kind`: 0 PNG, 1 JPEG, 2 WebP. At most 32 KiB. Owner only.
    #[action]
    fn setIcon(token_id: u32, hash: Checksum256, kind: u8) {
        let Some(kind) = IconType::from_u8(kind) else { abort_message("unknown image type") };
        run(Action::SetIcon { token: token_id, hash, kind });
    }

    #[action]
    fn removeIcon(token_id: u32) {
        run(Action::RemoveIcon { token: token_id });
    }

    /// Names the token the network charges in. The service itself, once.
    #[action]
    fn setSysToken(token_id: u32) {
        run(Action::SetSysToken { token: token_id });
    }

    /// Names the service asked before this token's actions (see
    /// `policy`), or the empty account for none. Owner only, until the
    /// policy is locked.
    #[action]
    fn setPolicy(token_id: u32, policy: AccountNumber) {
        run(Action::SetPolicy { token: token_id, policy: policy.value });
    }

    /// For the token's overriding policy only: moves `amount` from one
    /// account's balance to another's.
    #[action]
    fn polMove(token_id: u32, from: AccountNumber, to: AccountNumber, amount: u64, memo: String) {
        run(Action::PolicyMove { token: token_id, from: from.value, to: to.value, amount, memo });
    }

    /// For the token's overriding policy only: makes `amount` new tokens
    /// in `to`'s balance.
    #[action]
    fn polMint(token_id: u32, to: AccountNumber, amount: u64, memo: String) {
        run(Action::PolicyMint { token: token_id, to: to.value, amount, memo });
    }

    /// For the token's overriding policy only: destroys `amount` of
    /// `from`'s balance.
    #[action]
    fn polBurn(token_id: u32, from: AccountNumber, amount: u64, memo: String) {
        run(Action::PolicyBurn { token: token_id, from: from.value, amount, memo });
    }

    // What other services read.

    #[action]
    fn getToken(token_id: u32) -> Option<TokenRow> {
        TokenTable::read().get_index_pk().get(&token_id)
    }

    #[action]
    fn getBalance(token_id: u32, account: AccountNumber) -> u64 {
        Chain::own().balance(account.value, token_id).unwrap_or(0)
    }

    #[action]
    fn getPending(token_id: u32, creditor: AccountNumber, debitor: AccountNumber) -> u64 {
        Chain::own().pending(creditor.value, debitor.value, token_id)
    }

    /// What `custodian` holds for `account`.
    #[action]
    fn getHeld(token_id: u32, custodian: AccountNumber, account: AccountNumber) -> u64 {
        Chain::own().held(custodian.value, account.value, token_id)
    }

    /// The token the network charges in, or 0.
    #[action]
    fn getSysToken() -> u32 {
        Chain::own().config().sys_token
    }

    // The stored history, until the node indexes history events itself.

    /// One change to an account's holdings. `kind` is the number of the
    /// event in `tokens2_core::events`; `a` and `b` are the accounts it
    /// names (the second may be empty).
    #[event(history)]
    pub fn activity(
        token_id: u32,
        kind: u8,
        a: AccountNumber,
        b: AccountNumber,
        amount: u64,
        memo: String,
    ) {
    }

    /// One change to a token itself: created, settings, policy.
    #[event(history)]
    pub fn tokenLog(token_id: u32, kind: u8, value: u64, account: AccountNumber) {}
}

/// Writes a history event to the stored history.
pub(crate) mod stored {
    use crate::Wrapper;
    use psibase::AccountNumber;
    use tokens2_core::events::{Event, Source};

    pub fn record(event: &Event) {
        let kind = event.index();
        let n = AccountNumber::new;
        let log = Wrapper::emit().history();
        match event.clone() {
            Event::TokenCreated { token, precision, max_issued, .. } => {
                log.tokenLog(token, kind, max_issued, n(precision as u64));
            }
            Event::TokenFlagsSet { token, flags } => {
                log.tokenLog(token, kind, flags as u64, n(0));
            }
            Event::TokenPolicySet { token, policy, hooks } => {
                log.tokenLog(token, kind, hooks as u64, n(policy));
            }
            Event::Minted { token, to: a, amount, memo }
            | Event::Burned { token, account: a, amount, memo } => {
                log.activity(token, kind, n(a), n(0), amount, memo);
            }
            Event::Recalled { token, from, source, amount, memo } => {
                let b = match source {
                    Source::Balance => 0,
                    Source::Held(account) => account,
                    Source::Pending(debitor) => debitor,
                };
                log.activity(token, kind, n(from), n(b), amount, memo);
            }
            Event::Transferred { token, from: a, to: b, amount, memo }
            | Event::Credited { token, creditor: a, debitor: b, amount, memo }
            | Event::Debited { token, creditor: a, debitor: b, amount, memo }
            | Event::Uncredited { token, creditor: a, debitor: b, amount, memo }
            | Event::Rejected { token, creditor: a, debitor: b, amount, memo } => {
                log.activity(token, kind, n(a), n(b), amount, memo);
            }
            Event::Held { token, custodian, account, amount }
            | Event::Released { token, custodian, account, amount } => {
                log.activity(token, kind, n(custodian), n(account), amount, String::new());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;

//! An example token policy, and the test that a policy works on chain.
//!
//! A token whose owner names this service as its policy pays a tenth of
//! every transfer to this service's account. The rest is offered to the
//! receiver, who accepts it as they would any credit. It shows the three things
//! a policy can do: say which actions it wants to be asked about, act in
//! place of an action through the token service's policy-only actions,
//! and answer "skip".
#![allow(non_snake_case)]

#[psibase::service(name = "tok-fee")]
pub mod service {
    use psibase::*;
    use tokens2_core::hook;

    /// One part in this many of a transfer is the fee.
    const ONE_IN: u64 = 10;

    /// Asked once, when a token's owner sets this policy: it is asked
    /// about credits, and it overrides them.
    #[action]
    fn tokHooks(token_id: u32) -> u32 {
        let _ = token_id;
        hook::CREDIT | hook::OVERRIDE
    }

    /// A credit of `amount` from `sender` to `other` is about to happen.
    #[action]
    fn tokHook(
        hook: u32,
        token_id: u32,
        sender: AccountNumber,
        other: AccountNumber,
        amount: u64,
        text: String,
    ) -> u8 {
        // Only the token service asks; anyone else is told to carry on,
        // which moves nothing.
        if get_sender() != tokens2::SERVICE || hook != hook::CREDIT {
            return 0;
        }
        let me = get_service();
        let fee = if sender == me || other == me { 0 } else { amount / ONE_IN };
        let tokens = tokens2::Wrapper::call();
        if fee > 0 {
            // The fee is offered to this service like any credit, and this
            // service accepts it: nothing lands in an account without that
            // account's own act.
            tokens.polMove(token_id, sender, me, fee, "fee".to_string());
            tokens.debit(token_id, sender, fee, "fee".to_string());
        }
        if amount > fee {
            tokens.polMove(token_id, sender, other, amount - fee, text);
        }
        // Done: the token service does nothing more.
        2
    }
}

#[cfg(test)]
mod tests;

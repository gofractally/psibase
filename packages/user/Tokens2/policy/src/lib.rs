//! What a token's policy implements. A policy is any service; a token's
//! owner names one with `tokens2.setPolicy`.
#![allow(non_snake_case, unused_variables)]

/// What a token's policy implements. A policy is any service; a token's
/// owner names one with `setPolicy`.
#[psibase::service(name = "tok-policy", dispatch = false)]
pub mod policy {
    use psibase::AccountNumber;

    /// Which actions of `token_id` the policy wants to be asked about:
    /// `tokens2_core::hook` bits. Asked once, when the policy is set.
    #[action]
    fn tokHooks(token_id: u32) -> u32 {
        unimplemented!()
    }

    /// An action is about to happen. Answer 0 to let it, 1 to refuse it,
    /// 2 to have the token service do nothing more (which needs the
    /// override bit). `hook` is the action's bit; `other` is the other
    /// account of the action, or the empty account; `text` is the memo
    /// (empty for holding and releasing).
    #[action]
    fn tokHook(
        hook: u32,
        token_id: u32,
        sender: AccountNumber,
        other: AccountNumber,
        amount: u64,
        text: String,
    ) -> u8 {
        unimplemented!()
    }
}

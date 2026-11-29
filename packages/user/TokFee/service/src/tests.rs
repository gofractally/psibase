#![allow(non_snake_case)]

use crate::Wrapper;
use psibase::services::nft;
use psibase::*;
use tokens2::Wrapper as Tokens;

fn text(result: ChainEmptyResult) -> String {
    result.trace.error_text().unwrap_or_default()
}

#[psibase::test_case(packages("TokFee"))]
fn a_policy_overrides_a_transfer_on_chain(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let alice = account!("alice");
    let bob = account!("bob");
    let carol = account!("carol");
    for account in [alice, bob, carol] {
        chain.new_account(account)?;
    }
    let fee = Wrapper::SERVICE;
    let a = Tokens::push_from(&chain, alice);
    let read = Tokens::push(&chain);

    let token = a.create(2, 1_000_000).get()?;
    let nft_id = read.getToken(token).get()?.unwrap().nft;
    if nft::Wrapper::push(&chain).getNft(nft_id).get()?.unwrap().owner != alice {
        nft::Wrapper::push_from(&chain, alice).debit(nft_id, "".into()).get()?;
    }
    a.mint(token, 1000, "".into()).get()?;

    // Without a policy a credit waits to be accepted.
    a.credit(token, bob, 100, "plain".into()).get()?;
    assert_eq!(read.getPending(token, alice, bob).get()?, 100);
    a.uncredit(token, bob, 100, "".into()).get()?;

    // The policy-only actions are refused to everyone while there is no policy.
    let stolen = Tokens::push_from(&chain, fee).polMove(token, alice, fee, 1, "".into());
    assert!(text(stolen).contains("only the token's policy may do this"));

    a.setPolicy(token, fee).get()?;
    let t = read.getToken(token).get()?.unwrap();
    assert_eq!(t.policy, fee);
    assert_eq!(t.hooks, tokens2_core::hook::CREDIT | tokens2_core::hook::OVERRIDE);

    // With it, the policy acts in place of the credit: a tenth to the
    // policy's account, which accepts it itself, and the rest offered to
    // the receiver, who has not said they accept this token directly.
    a.credit(token, bob, 100, "with fee".into()).get()?;
    assert_eq!(read.getBalance(token, alice).get()?, 900);
    assert_eq!(read.getBalance(token, fee).get()?, 10);
    assert_eq!(read.getBalance(token, bob).get()?, 0);
    assert_eq!(read.getPending(token, alice, bob).get()?, 90);
    Tokens::push_from(&chain, bob).debit(token, alice, 90, "".into()).get()?;
    assert_eq!(read.getBalance(token, bob).get()?, 90);
    // Once bob accepts this token directly, it arrives directly.
    Tokens::push_from(&chain, bob).setBalConf(token, 0, true).get()?;
    a.credit(token, bob, 100, "again".into()).get()?;
    assert_eq!(read.getBalance(token, alice).get()?, 800);
    assert_eq!(read.getBalance(token, bob).get()?, 180);
    assert_eq!(read.getBalance(token, fee).get()?, 20);
    assert_eq!(read.getPending(token, alice, bob).get()?, 0);

    // If the policy's own moves fail, the whole action fails.
    let too_much = a.credit(token, bob, 5000, "".into());
    assert!(text(too_much).contains("insufficient balance"));
    assert_eq!(read.getBalance(token, alice).get()?, 800);

    // Still only the policy, and only for its token.
    let by_owner = a.polMove(token, bob, alice, 1, "".into());
    assert!(text(by_owner).contains("only the token's policy may do this"));
    let other = a.create(0, 10).get()?;
    let by_policy = Tokens::push_from(&chain, fee).polMint(other, fee, 1, "".into());
    assert!(text(by_policy).contains("only the token's policy may do this"));

    // An overriding policy and "unrecallable" exclude each other.
    let unrecallable = a.setTokenConf(token, 1, true);
    assert!(text(unrecallable).contains("unrecallable token cannot have an overriding policy"));

    // Locked: the owner can no longer take the policy off.
    a.setTokenConf(token, 2, true).get()?;
    let unset = a.setPolicy(token, AccountNumber::new(0));
    assert!(text(unset).contains("policy is locked"));

    // Someone other than the token service asking the policy moves nothing.
    Wrapper::push_from(&chain, carol)
        .tokHook(tokens2_core::hook::CREDIT, token, alice, carol, 500, "".into())
        .get()?;
    assert_eq!(read.getBalance(token, alice).get()?, 800);
    assert_eq!(read.getBalance(token, carol).get()?, 0);
    Ok(())
}

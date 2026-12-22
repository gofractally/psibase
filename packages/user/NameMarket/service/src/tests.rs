use crate::Wrapper;
use psibase::services::{accounts, auth_delegate, auth_none, nft::Wrapper as Nft};
use psibase::*;

const ALICE: AccountNumber = account!("alice");
const BOB: AccountNumber = account!("bob");
const NAME: &str = "bluebird";
const ACCOUNT: AccountNumber = account!("bluebird");
const ID: u32 = 42_001;

fn setup(chain: &Chain) -> Result<(), psibase::Error> {
    chain.new_account(ALICE)?;
    chain.new_account(BOB)?;
    Ok(())
}

fn buy_and_hold(chain: &Chain) -> Result<(), psibase::Error> {
    Wrapper::push_from(chain, ALICE)
        .buy(NAME.into(), ID, None, 0u64.into())
        .get()?;
    let alice = Nft::push_from(chain, ALICE);
    let offer = alice.getCredRecord(ID).get()?.expect("pending voucher");
    assert_eq!(offer.creditor, Wrapper::SERVICE);
    assert_eq!(offer.debitor, ALICE);
    alice.debit(ID, "".into()).get()?;
    let voucher = alice.getNft(ID).get()?.expect("held voucher");
    assert_eq!(voucher.issuer, Wrapper::SERVICE);
    assert_eq!(voucher.owner, ALICE);
    assert!(alice.getCredRecord(ID).get()?.is_none());
    Ok(())
}

fn assert_redeemed(chain: &Chain, owner: AccountNumber) -> Result<(), psibase::Error> {
    assert!(!Nft::push_from(chain, owner).exists(ID).get()?);
    assert_eq!(
        accounts::Wrapper::push_from(chain, owner)
            .getAuthOf(ACCOUNT)
            .get()?,
        auth_delegate::SERVICE
    );
    assert_eq!(
        auth_delegate::Wrapper::push_from(chain, owner)
            .getOwner(ACCOUNT)
            .get()?,
        Some(owner)
    );
    Ok(())
}

#[psibase::test_case(packages("NameMarket"))]
fn free_purchase_holds_the_name_until_redemption(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    setup(&chain)?;
    buy_and_hold(&chain)?;
    assert!(accounts::Wrapper::push_from(&chain, ALICE)
        .exists(ACCOUNT)
        .get()?);
    assert_eq!(
        auth_delegate::Wrapper::push_from(&chain, ALICE)
            .getOwner(ACCOUNT)
            .get()?,
        Some(Wrapper::SERVICE)
    );
    assert!(Wrapper::push_from(&chain, BOB)
        .buy(NAME.into(), ID + 1, None, 0u64.into())
        .get()
        .is_err());
    assert!(Wrapper::push_from(&chain, ALICE).claim(ID).get().is_err());
    assert_eq!(
        Nft::push_from(&chain, ALICE)
            .getNft(ID)
            .get()?
            .unwrap()
            .owner,
        ALICE
    );
    Ok(())
}

#[psibase::test_case(packages("NameMarket"))]
fn recipient_can_redeem_a_transferred_voucher(chain: psibase::Chain) -> Result<(), psibase::Error> {
    setup(&chain)?;
    buy_and_hold(&chain)?;
    Nft::push_from(&chain, ALICE)
        .credit(ID, BOB, "".into())
        .get()?;
    let bob = Nft::push_from(&chain, BOB);
    bob.debit(ID, "".into()).get()?;
    assert_eq!(bob.getNft(ID).get()?.unwrap().owner, BOB);
    bob.credit(ID, Wrapper::SERVICE, "".into()).get()?;
    Wrapper::push_from(&chain, BOB).claim(ID).get()?;
    assert_redeemed(&chain, BOB)
}

#[psibase::test_case(packages("NameMarket"))]
fn only_the_offerer_can_claim(chain: psibase::Chain) -> Result<(), psibase::Error> {
    setup(&chain)?;
    buy_and_hold(&chain)?;
    let alice = Nft::push_from(&chain, ALICE);
    alice.credit(ID, Wrapper::SERVICE, "".into()).get()?;
    assert!(Wrapper::push_from(&chain, BOB).claim(ID).get().is_err());
    let offer = alice
        .getCredRecord(ID)
        .get()?
        .expect("offer must survive rejection");
    assert_eq!(offer.creditor, ALICE);
    assert_eq!(offer.debitor, Wrapper::SERVICE);
    Wrapper::push_from(&chain, ALICE).claim(ID).get()?;
    assert_redeemed(&chain, ALICE)
}

#[psibase::test_case(packages("NameMarket"))]
fn direct_burn_permanently_retires_the_name(chain: psibase::Chain) -> Result<(), psibase::Error> {
    setup(&chain)?;
    buy_and_hold(&chain)?;
    let alice = Nft::push_from(&chain, ALICE);
    alice.burn(ID).get()?;
    assert!(!alice.exists(ID).get()?);
    let accounts = accounts::Wrapper::push_from(&chain, ALICE);
    assert_eq!(accounts.getAuthOf(ACCOUNT).get()?, auth_none::SERVICE);
    assert!(Wrapper::push_from(&chain, ALICE).claim(ID).get().is_err());
    // A fresh ID distinguishes a retired name from an unavailable burned NFT ID.
    assert!(Wrapper::push_from(&chain, BOB)
        .buy(NAME.into(), ID + 1, None, 0u64.into())
        .get()
        .is_err());
    assert!(accounts.exists(ACCOUNT).get()?);
    assert_eq!(accounts.getAuthOf(ACCOUNT).get()?, auth_none::SERVICE);
    Ok(())
}

#[psibase::test_case(packages("NameMarket"))]
fn buy_and_redeem_is_atomic(chain: psibase::Chain) -> Result<(), psibase::Error> {
    setup(&chain)?;
    let submit = |claim_id| {
        let market = Wrapper::pack_from(ALICE);
        let nft = Nft::pack_from(ALICE);
        let mut trx = Transaction {
            tapos: Default::default(),
            actions: vec![
                market.buy(NAME.into(), ID, None, 0u64.into()),
                nft.debit(ID, "".into()),
                nft.credit(ID, Wrapper::SERVICE, "".into()),
                market.claim(claim_id),
            ],
            claims: vec![],
        };
        chain.fill_tapos(&mut trx, 2);
        chain.push(&SignedTransaction {
            transaction: psibase::psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        })
    };
    assert!(submit(ID + 1).error.is_some());
    assert!(!accounts::Wrapper::push_from(&chain, ALICE)
        .exists(ACCOUNT)
        .get()?);
    assert!(!Nft::push_from(&chain, ALICE).exists(ID).get()?);
    let trace = submit(ID);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    assert_redeemed(&chain, ALICE)
}

#[psibase::test_case(packages("Genesis", "NameMarket"))]
fn paid_purchase_checks_the_quote_and_collects_once(chain: Chain) -> Result<(), psibase::Error> {
    use psibase::services::{
        tokens::{Address, Kind, Terms, TransferFlags, Wrapper as Tokens},
        virtual_server,
    };
    use psibase::tester::PRODUCER_ACCOUNT;
    setup(&chain)?;
    let token = virtual_server::Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .get_billing_token()
        .get()?
        .unwrap();
    let alice = Tokens::push_from(&chain, ALICE);
    alice.accept(token).get()?;
    genesis::Wrapper::push_from(&chain, PRODUCER_ACCOUNT)
        .release(ALICE, 1000u64.into())
        .get()?;
    let submit = |quoted_token, price: u64| {
        let mut trx = Transaction {
            tapos: Default::default(),
            claims: vec![],
            actions: vec![
                Tokens::pack_from(ALICE).transfer(
                    token,
                    Address::own(ALICE),
                    Address::tagged(ALICE, Wrapper::SERVICE, Kind::FIRST_FREE, u64::from(ID)),
                    1000u64.into(),
                    "".into(),
                    vec![],
                    TransferFlags::NONE,
                    Terms::NONE,
                ),
                Wrapper::pack_from(ALICE).buy("bluejay".into(), ID, quoted_token, price.into()),
                Nft::pack_from(ALICE).debit(ID, "".into()),
            ],
        };
        chain.fill_tapos(&mut trx, 2);
        chain.push(&SignedTransaction {
            transaction: psibase::psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        })
    };
    assert!(submit(Some(token), 999).error.is_some());
    assert!(submit(Some(token.wrapping_add(1)), 1000).error.is_some());
    assert_eq!(alice.getBalance(token, ALICE).get()?.value, 1000);
    let trace = submit(Some(token), 1000);
    assert!(trace.error.is_none(), "{:?}", trace.error_text());
    assert_eq!(alice.getBalance(token, ALICE).get()?.value, 0);
    assert_eq!(
        Tokens::push_from(&chain, Wrapper::SERVICE)
            .getBalance(token, Wrapper::SERVICE)
            .get()?
            .value,
        1000
    );
    Ok(())
}

#[psibase::test_case(packages("NameMarket"))]
fn free_price_boundary_and_market_controls(chain: psibase::Chain) -> Result<(), psibase::Error> {
    setup(&chain)?;
    let buyer = Wrapper::push_from(&chain, ALICE);
    assert!(buyer
        .buy("bluejay".into(), ID, None, 0u64.into())
        .get()
        .is_err());
    assert!(buyer.disable(8).get().is_err());
    let admin = Wrapper::push(&chain);
    admin.disable(8).get()?;
    admin.init().get()?;
    assert!(buyer.buy(NAME.into(), ID, None, 0u64.into()).get().is_err());
    buyer
        .buy("abcdefghijklmnopqrstuvwx".into(), ID + 1, None, 0u64.into())
        .get()?;
    assert!(buyer.enable(8).get().is_err());
    admin.enable(8).get()?;
    buy_and_hold(&chain)
}

#[psibase::test_case(packages("NameMarket"))]
fn invalid_names_do_not_consume_the_voucher_id(
    chain: psibase::Chain,
) -> Result<(), psibase::Error> {
    setup(&chain)?;
    let buyer = Wrapper::push_from(&chain, ALICE);
    for name in [
        "",
        "blue!bird",
        "blue bird",
        "x-reserved",
        "bluebird+1",
        "#ozfpdizuzqoya",
        "abcdefghijklmnopqrstuvwxy",
    ] {
        assert!(
            buyer.buy(name.into(), ID, None, 0u64.into()).get().is_err(),
            "accepted invalid name {name:?}"
        );
        assert!(!Nft::push_from(&chain, ALICE).exists(ID).get()?);
    }
    buy_and_hold(&chain)
}

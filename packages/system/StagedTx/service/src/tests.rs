#![allow(non_snake_case)]

#[cfg(test)]
mod tests {
    use crate::Wrapper;

    use psibase::services::accounts::Wrapper as Accounts;
    use psibase::services::auth_delegate::Wrapper as AuthDelegate;
    use psibase::services::nft as Nft;
    use psibase::*;
    use Nft::Nft as NftRecord;

    /// How many NFTs `user` owns.
    ///
    /// The nft service lists an account's NFTs for that account alone, and
    /// the accounts here cannot always sign in to ask (their authorization
    /// is what these tests change). So each NFT is looked up by its id,
    /// which anybody may do: ids are given out in order from 1, and
    /// nothing here burns one.
    fn get_nr_nfts(chain: &Chain, user: AccountNumber) -> Result<usize, psibase::Error> {
        let nfts = Nft::Wrapper::push(chain);
        let mut owned = 0;
        for id in 1.. {
            match nfts.getNft(id).get()? {
                Some(NftRecord { owner, .. }) => owned += usize::from(owner == user),
                None => break,
            }
        }
        Ok(owned)
    }

    /// A sequenced transaction (gofractally/psibase#2512) built by the Rust
    /// tester: its sequence is its first sender's, greater each time, and
    /// stored in the account's row; a propose made that way is a staged
    /// transaction like any other.
    #[psibase::test_case(packages("StagedTx"))]
    fn test_sequenced_transactions(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init();
        let alice = account!("alice");
        chain.new_account(alice).unwrap();
        let bob = account!("bob");
        chain.new_account(bob).unwrap();
        chain.start_block();

        let last = |who: AccountNumber| -> Result<u32, psibase::Error> {
            Ok(Accounts::push(&chain)
                .getAccount(who)
                .get()?
                .unwrap()
                .txSequence)
        };
        let push = |sender: AccountNumber, sequence: u32| {
            let propose = Wrapper::pack_from(sender).propose(
                vec![Action {
                    sender: bob,
                    service: account!("nop"),
                    method: MethodNumber::from("nop"),
                    rawData: psio::to_pssz(&sequence).into(),
                }],
                false,
            );
            let mut trx = Transaction {
                actions: vec![propose],
                ..Default::default()
            };
            chain.fill_tapos_sequenced(&mut trx, sequence);
            ChainEmptyResult {
                trace: chain.push(&SignedTransaction {
                    transaction: psio::pssz::Nested::new(&trx).unwrap(),
                    proofs: vec![],
                    subjectiveData: None,
                }),
            }
        };
        assert_eq!(last(alice)?, 0);
        push(alice, 1_000).get()?;
        assert_eq!(last(alice)?, 1_000);
        push(alice, 1_001).get()?;
        // Equal and lower are refused, and use nothing.
        push(alice, 1_001).match_error("is not above the last of alice")?;
        push(alice, 7).match_error("is not above the last of alice")?;
        assert_eq!(last(alice)?, 1_001);
        // Bob's are his own.
        push(bob, 5).get()?;
        assert_eq!(last(bob)?, 5);
        assert_eq!(last(alice)?, 1_001);
        // A gap is fine, and holds in a later block.
        push(alice, 2_000).get()?;
        chain.start_block();
        push(alice, 1_999).match_error("is not above the last of alice")?;
        push(alice, 2_001).get()?;
        Ok(())
    }

    #[psibase::test_case(packages("StagedTx", "Nft", "AuthSig"))]
    fn test_propose(chain: psibase::Chain) -> Result<(), psibase::Error> {
        Wrapper::push(&chain).init();

        let alice = account!("alice");
        chain.new_account(alice).unwrap();

        let bob = account!("bob");
        chain.new_account(bob).unwrap();

        assert_eq!(get_nr_nfts(&chain, bob)?, 0);

        let id = Wrapper::push_from(&chain, alice)
            .propose(
                vec![Action {
                    sender: bob,
                    service: Nft::SERVICE,
                    method: MethodNumber::from("mint"),
                    rawData: psio::to_pssz(&Nft::action_structs::mint { nftId: None }).into(),
                }],
                true,
            )
            .get()?;

        assert_eq!(get_nr_nfts(&chain, bob)?, 0);

        let txid = Wrapper::push(&chain).get_staged_tx(id).get()?.txid;

        Wrapper::push_from(&chain, bob).accept(id, txid).get()?;

        assert_eq!(get_nr_nfts(&chain, bob)?, 1);

        Ok(())
    }

    struct TestTransaction<'a> {
        chain: &'a Chain,
        id: u32,
        account: AccountNumber,
    }

    impl<'a> TestTransaction<'a> {
        // Creates a new staged transaction that must be approved
        // by all the given accounts
        pub fn new(chain: &'a Chain, accounts: &[AccountNumber]) -> Result<Self, Error> {
            let id = Wrapper::push(&chain)
                .propose(
                    accounts
                        .iter()
                        .map(|account| Nft::Wrapper::pack_from(*account).mint(None))
                        .collect(),
                    true,
                )
                .get()?;
            Ok(Self {
                chain,
                id,
                account: accounts[0],
            })
        }
        // Returns true if the staged transaction was executed
        pub fn approve(&self, account: AccountNumber) -> Result<bool, Error> {
            let prev_nfts = get_nr_nfts(self.chain, self.account)?;
            let txid = Wrapper::push(self.chain).get_staged_tx(self.id).get()?.txid;
            Wrapper::push_from(self.chain, account)
                .accept(self.id, txid)
                .get()?;
            Ok(get_nr_nfts(self.chain, self.account)? != prev_nfts)
        }
    }

    #[psibase::test_case(packages("StagedTx"))]
    fn test_change_auth_serv(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        let bob = account!("bob");
        chain.new_account(bob)?;
        let carol = account!("carol");
        chain.new_account(carol)?;

        let tx = TestTransaction::new(&chain, &[alice, bob])?;
        assert!(!tx.approve(alice)?);

        // Setting the account owner should invalidate the approval from alice
        AuthDelegate::push_from(&chain, alice)
            .setOwner(carol)
            .get()?;
        Accounts::push_from(&chain, alice)
            .setAuthServ(AuthDelegate::SERVICE)
            .get()?;

        assert!(!tx.approve(bob)?);
        assert!(tx.approve(carol)?);
        Ok(())
    }

    #[psibase::test_case(packages("StagedTx"))]
    fn test_change_set_unused_owner(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        let bob = account!("bob");
        chain.new_account(bob)?;
        let carol = account!("carol");
        chain.new_account(carol)?;

        let tx = TestTransaction::new(&chain, &[alice, bob])?;
        assert!(!tx.approve(alice)?);

        // This should have no effect, because auth-delegate is not alice's
        // auth service
        AuthDelegate::push_from(&chain, alice)
            .setOwner(carol)
            .get()?;

        assert!(tx.approve(bob)?);

        Ok(())
    }

    #[psibase::test_case(packages("StagedTx"))]
    fn test_change_owner(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        let bob = account!("bob");
        chain.new_account(bob)?;
        let carol = account!("carol");
        chain.new_account(carol)?;
        let dave = account!("dave");
        chain.new_account(dave)?;

        AuthDelegate::push_from(&chain, alice)
            .setOwner(carol)
            .get()?;
        Accounts::push_from(&chain, alice)
            .setAuthServ(AuthDelegate::SERVICE)
            .get()?;

        let tx = TestTransaction::new(&chain, &[alice, bob])?;
        assert!(!tx.approve(alice)?);

        // Changing the account owner should invalidate the approval from alice
        AuthDelegate::push_from(&chain, alice)
            .setOwner(dave)
            .get()?;

        assert!(!tx.approve(bob)?);
        assert!(tx.approve(dave)?);

        Ok(())
    }

    #[psibase::test_case(packages("StagedTx"))]
    fn test_change_auth_chained(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        let bob = account!("bob");
        chain.new_account(bob)?;
        let carol = account!("carol");
        chain.new_account(carol)?;
        let dave = account!("dave");
        chain.new_account(dave)?;

        AuthDelegate::push_from(&chain, alice)
            .setOwner(carol)
            .get()?;
        Accounts::push_from(&chain, alice)
            .setAuthServ(AuthDelegate::SERVICE)
            .get()?;

        let tx = TestTransaction::new(&chain, &[alice, bob])?;
        assert!(!tx.approve(carol)?);

        // Changing the account owner should invalidate the approval from carol
        AuthDelegate::push_from(&chain, carol)
            .setOwner(dave)
            .get()?;
        Accounts::push_from(&chain, carol)
            .setAuthServ(AuthDelegate::SERVICE)
            .get()?;

        assert!(!tx.approve(bob)?);
        assert!(tx.approve(dave)?);

        Ok(())
    }

    #[psibase::test_case(packages("StagedTx"))]
    fn test_change_owner_chained(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        let bob = account!("bob");
        chain.new_account(bob)?;
        let carol = account!("carol");
        chain.new_account(carol)?;
        let dave = account!("dave");
        chain.new_account(dave)?;
        let eliza = account!("eliza");
        chain.new_account(eliza)?;

        AuthDelegate::push_from(&chain, alice)
            .setOwner(carol)
            .get()?;
        Accounts::push_from(&chain, alice)
            .setAuthServ(AuthDelegate::SERVICE)
            .get()?;
        AuthDelegate::push_from(&chain, carol)
            .setOwner(dave)
            .get()?;
        Accounts::push_from(&chain, carol)
            .setAuthServ(AuthDelegate::SERVICE)
            .get()?;

        let tx = TestTransaction::new(&chain, &[alice, bob])?;
        assert!(!tx.approve(carol)?);

        // Changing the account owner should invalidate the approval from carol
        AuthDelegate::push_from(&chain, carol)
            .setOwner(eliza)
            .get()?;

        assert!(!tx.approve(bob)?);
        assert!(tx.approve(eliza)?);

        Ok(())
    }
}

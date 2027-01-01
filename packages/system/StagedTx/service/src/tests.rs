#![allow(non_snake_case)]

#[cfg(test)]
mod tests {
    use crate::Wrapper;

    use psibase::services::accounts::{NewAccountMode, Wrapper as Accounts, HELD};
    use psibase::services::auth_delegate::Wrapper as AuthDelegate;
    use psibase::services::nft as Nft;
    use psibase::services::tokens as Tokens;
    use psibase::services::transact::Wrapper as Transact;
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

    // -----------------------------------------------------------------
    // An account the accounts service holds (`accounts::freeze`): the
    // accounts service decides for it, and says no.

    /// The accounts service holds `who`, sent as its own account.
    fn hold(chain: &Chain, who: AccountNumber) -> Result<(), psibase::Error> {
        Accounts::push(chain).freeze(vec![who], None).get()
    }

    fn release(chain: &Chain, who: AccountNumber) -> Result<(), psibase::Error> {
        Accounts::push(chain).unfreeze(vec![who], None).get()
    }

    /// What a transaction sent as a held account is refused with.
    fn held_words(who: AccountNumber) -> String {
        format!("{who} is held: nothing can be done as it until the hold is released")
    }

    /// Of an account's row: its auth service, its two numbers and its
    /// state.
    fn row_of(
        chain: &Chain,
        who: AccountNumber,
    ) -> Result<(AccountNumber, u64, u32, u8), psibase::Error> {
        let row = Accounts::push(chain).getAccount(who).get()?.unwrap();
        Ok((row.authService, row.authSequence, row.txSequence, row.state))
    }

    /// `sender` mints an NFT, by a transaction of its own sequence.
    fn mint_sequenced(chain: &Chain, sender: AccountNumber) -> ChainEmptyResult {
        let mut trx = Transaction {
            actions: vec![Nft::Wrapper::pack_from(sender).mint(None)],
            ..Default::default()
        };
        chain.fill_tapos_sequenced(&mut trx, chain.next_sequence(sender));
        let trace = chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: vec![],
            subjectiveData: None,
        });
        chain.start_block();
        ChainEmptyResult { trace }
    }

    /// `owned` is made an account of `auth-delg` with the owner `owner`.
    fn own(
        chain: &Chain,
        owned: AccountNumber,
        owner: AccountNumber,
    ) -> Result<(), psibase::Error> {
        AuthDelegate::push_from(chain, owned)
            .setOwner(owner)
            .get()?;
        Accounts::push_from(chain, owned)
            .setAuthServ(AuthDelegate::SERVICE)
            .get()
    }

    /// A HELD ACCOUNT SENDS NOTHING, AND ITS ROW IS WHAT IT WAS BUT FOR
    /// THE HOLD. A transaction sent as the account is refused in words
    /// that say why, whether it goes by a hash or by the account's
    /// sequence; nobody else's is. `freeze` and `unfreeze` set and clear
    /// one bit of the row: the auth service, `authSequence` and
    /// `txSequence` stay, a second `freeze` changes nothing, and
    /// `getAuthOf` answers the auth service throughout while `decider`
    /// answers the accounts service for as long as the hold lasts.
    ///
    /// Faults it catches: the auth service asked for a held sender
    /// (Transact, of a transaction by hash; the accounts service's
    /// `useTxSeq`, of a sequenced one); the refusal said in Transact's
    /// words for any failed authorization; a hold that takes the auth
    /// service or moves a number; a release that leaves the hold.
    #[psibase::test_case(packages("StagedTx"))]
    fn a_held_account_sends_nothing_and_keeps_its_row(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        let bob = account!("bob");
        chain.new_account(bob)?;
        let mint = |sender| Nft::Wrapper::push_from(&chain, sender).mint(None);
        let decider = |who| Accounts::push(&chain).decider(who).get();
        let auth_of = |who| Accounts::push(&chain).getAuthOf(who).get();

        mint(alice).get()?;
        mint_sequenced(&chain, alice).get()?;
        let (auth, auth_sequence, tx_sequence, state) = row_of(&chain, alice)?;
        assert_eq!(state, 0);
        assert_eq!(decider(alice)?, auth);

        for _again in 0..2 {
            hold(&chain, alice)?;
            assert_eq!(
                row_of(&chain, alice)?,
                (auth, auth_sequence, tx_sequence, HELD)
            );
        }
        assert_eq!(decider(alice)?, Accounts::SERVICE);
        assert_eq!(auth_of(alice)?, auth);
        mint(alice).match_error(&held_words(alice))?;
        mint_sequenced(&chain, alice).match_error(&held_words(alice))?;
        assert_eq!(
            row_of(&chain, alice)?,
            (auth, auth_sequence, tx_sequence, HELD)
        );
        assert_eq!(get_nr_nfts(&chain, alice)?, 2);
        // (nobody else is held)
        assert_eq!(decider(bob)?, auth);
        mint(bob).get()?;

        for _again in 0..2 {
            release(&chain, alice)?;
            assert_eq!(
                row_of(&chain, alice)?,
                (auth, auth_sequence, tx_sequence, 0)
            );
        }
        assert_eq!(decider(alice)?, auth);
        mint(alice).get()?;
        mint_sequenced(&chain, alice).get()?;
        assert_eq!(get_nr_nfts(&chain, alice)?, 4);
        Ok(())
    }

    /// NOBODY IS THE ACCOUNTS SERVICE'S TO MANAGE. `setAuthServ` to it is
    /// refused, no account is made with it, and it says so itself to
    /// whoever asks it to take an account (`canAuthUserSys`). An account
    /// that is not one has no decider, as it has no auth service.
    ///
    /// Fault it catches: an account whose auth service is the one that
    /// answers no to everything, by its own choice or its maker's: no
    /// release gives it back.
    #[psibase::test_case(packages("StagedTx"))]
    fn nobody_has_the_accounts_service_as_its_auth_service(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        const NOT_AN_AUTH_SERVICE: &str = "accounts cannot be an account's auth service";
        let alice = account!("alice");
        chain.new_account(alice)?;
        let before = row_of(&chain, alice)?;

        Accounts::push_from(&chain, alice)
            .setAuthServ(Accounts::SERVICE)
            .match_error(NOT_AN_AUTH_SERVICE)?;
        assert_eq!(row_of(&chain, alice)?, before);
        let made = account!("madewithit");
        Accounts::push_from(&chain, alice)
            .newAccount(made, Accounts::SERVICE, NewAccountMode::RequireNew)
            .match_error(NOT_AN_AUTH_SERVICE)?;
        assert!(!Accounts::push(&chain).exists(made).get()?);
        Accounts::push_from(&chain, alice)
            .canAuthUserSys(alice)
            .match_error(NOT_AN_AUTH_SERVICE)?;

        Accounts::push(&chain)
            .decider(made)
            .match_error("account madewithit does not exist")?;
        Ok(())
    }

    /// WHOEVER STANDS BEHIND A HELD ACCOUNT ACTS AS IT NO MORE, AND A
    /// HELD ACCOUNT STANDS BEHIND NOBODY. Bob owns `owned` (auth-delg).
    ///
    /// While `owned` is held, bob's `actAs` for it is refused: auth-delg
    /// asks Transact to run the action as `owned`, and is the account's
    /// auth service, not its decider.
    ///
    /// While bob is held, what is sent as `owned` is refused: the owner's
    /// decider is asked, not the owner's auth service.
    ///
    /// A numbered sub-account's base account runs any action as it
    /// unasked, and not while the sub-account is held: `sub` owns `kept`,
    /// and bob has Transact run `actAs` as `sub`. Held, that is refused
    /// to bob as to anybody; released, it is taken again.
    ///
    /// Faults it catches: an auth service running any action as an
    /// account it manages whatever the hold, and the base account of a
    /// sub-account running any action as it whatever the hold (Transact's
    /// `runAs`); the owner's auth service asked whatever the hold
    /// (auth-delg's `checkAuthSys`).
    #[psibase::test_case(packages("StagedTx"))]
    fn a_hold_stops_the_owner_and_the_owned(chain: psibase::Chain) -> Result<(), psibase::Error> {
        const NOT_AUTHORIZED: &str = "runAs: caller is not authorized";
        let bob = account!("bob");
        chain.new_account(bob)?;
        let owned = account!("bobowned");
        chain.new_account(owned)?;
        own(&chain, owned, bob)?;
        let mint_as = |account| Nft::Wrapper::pack_from(account).mint(None);
        let act_as =
            |account| AuthDelegate::push_from(&chain, bob).actAs(account, vec![mint_as(account)]);

        act_as(owned).get()?;
        Nft::Wrapper::push_from(&chain, owned).mint(None).get()?;
        assert_eq!(get_nr_nfts(&chain, owned)?, 2);

        // The owned account is held.
        hold(&chain, owned)?;
        act_as(owned).match_error(NOT_AUTHORIZED)?;
        Nft::Wrapper::push_from(&chain, owned)
            .mint(None)
            .match_error(&held_words(owned))?;
        release(&chain, owned)?;
        act_as(owned).get()?;
        assert_eq!(get_nr_nfts(&chain, owned)?, 3);

        // The owner is held.
        hold(&chain, bob)?;
        Nft::Wrapper::push_from(&chain, owned)
            .mint(None)
            .match_error("Authorization for bobowned")?;
        release(&chain, bob)?;
        Nft::Wrapper::push_from(&chain, owned).mint(None).get()?;
        assert_eq!(get_nr_nfts(&chain, owned)?, 4);

        // A numbered sub-account, held: its base account runs nothing as
        // it.
        let sub = account!("bob+1");
        Accounts::push_from(&chain, bob)
            .newAccount(sub, row_of(&chain, bob)?.0, NewAccountMode::RequireNew)
            .get()?;
        let kept = account!("keptbysub");
        chain.new_account(kept)?;
        own(&chain, kept, sub)?;
        let through_sub = || {
            Transact::push_from(&chain, bob).runAs(
                AuthDelegate::pack_from(sub).actAs(kept, vec![mint_as(kept)]),
                vec![],
            )
        };
        through_sub().get()?;
        hold(&chain, sub)?;
        through_sub().match_error(NOT_AUTHORIZED)?;
        release(&chain, sub)?;
        through_sub().get()?;
        assert_eq!(get_nr_nfts(&chain, kept)?, 2);
        Ok(())
    }

    /// WITHIN ONE `actAs`, AN ACTION THAT PUTS THE OWNER ON HOLD ENDS THE
    /// OWNER'S WORD FOR THE ACTIONS AFTER IT. Before each action it runs
    /// as the owned account, auth-delg asks who decides for the owner.
    /// The owned account here is the accounts service's own, the one
    /// account anybody is held as: bob has it hold bob and then mint. The
    /// mint is refused and the whole transaction with it, so bob is not
    /// held. The other way round both are taken.
    ///
    /// Fault it catches: the owner's auth service asked whatever the hold
    /// (auth-delg's `actAs`).
    #[psibase::test_case(packages("StagedTx"))]
    fn an_owner_held_within_its_own_act_as_covers_nothing_after_it(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let bob = account!("bob");
        chain.new_account(bob)?;
        let carol = account!("carol");
        chain.new_account(carol)?;
        own(&chain, Accounts::SERVICE, bob)?;
        let hold_bob = || Accounts::pack_from(Accounts::SERVICE).freeze(vec![bob], None);
        let mint = || Nft::Wrapper::pack_from(Accounts::SERVICE).mint(None);
        let act_as = |actions: Vec<Action>| {
            AuthDelegate::push_from(&chain, bob).actAs(Accounts::SERVICE, actions)
        };
        let state_of_bob = || -> Result<u8, psibase::Error> {
            Ok(Accounts::push_from(&chain, carol)
                .getAccount(bob)
                .get()?
                .unwrap()
                .state)
        };

        act_as(vec![hold_bob(), mint()])
            .match_error("the owner's authorization does not cover nft::mint")?;
        assert_eq!(state_of_bob()?, 0);
        assert_eq!(get_nr_nfts(&chain, Accounts::SERVICE)?, 0);

        act_as(vec![mint(), hold_bob()]).get()?;
        assert_eq!(state_of_bob()?, HELD);
        assert_eq!(get_nr_nfts(&chain, Accounts::SERVICE)?, 1);
        Ok(())
    }

    /// A HELD ACCOUNT IN THE MIDDLE OF A CHAIN OF OWNERS PASSES NOTHING
    /// ON. Top owns middle, middle owns bottom: top has Transact run an
    /// action as bottom, which holds because top stands behind bottom
    /// through middle. While middle is held it stands behind nobody.
    ///
    /// Fault it catches: Transact's walk from an account to those that
    /// stand behind it going by an account's auth service whatever the
    /// hold.
    #[psibase::test_case(packages("StagedTx"))]
    fn a_held_account_in_a_chain_of_owners_passes_nothing_on(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let top = account!("topowner");
        chain.new_account(top)?;
        let middle = account!("middleowner");
        chain.new_account(middle)?;
        let bottom = account!("bottomowned");
        chain.new_account(bottom)?;
        own(&chain, middle, top)?;
        own(&chain, bottom, middle)?;
        let as_bottom = || {
            Transact::push_from(&chain, top)
                .runAs(Nft::Wrapper::pack_from(bottom).mint(None), vec![])
        };

        as_bottom().get()?;
        hold(&chain, middle)?;
        as_bottom().match_error("runAs: caller is not authorized")?;
        release(&chain, middle)?;
        as_bottom().get()?;
        assert_eq!(get_nr_nfts(&chain, bottom)?, 2);
        Ok(())
    }

    /// WHAT IS STAGED AS A HELD ACCOUNT WAITS FOR ITS RELEASE. It is not
    /// executed, whoever accepted it and whenever: the account's own
    /// acceptance, given before the hold, is no longer enough. It is not
    /// lost either: a stranger's rejection does not delete it, and after
    /// the release it is executed as it was accepted.
    ///
    /// The same of an account whose owner is held: the acceptance the
    /// owned account gave is its owner's, and a held owner's is none.
    ///
    /// Faults it catches: the auth service of a staged action's sender
    /// asked whatever the hold (staged-tx); the owner's auth service
    /// asked whatever the hold (auth-delg's `isAuthSys`); the accounts
    /// service answering a rejection as `auth-none` does, yes to
    /// everybody (a stranger deletes what waits).
    #[psibase::test_case(packages("StagedTx"))]
    fn what_is_staged_as_a_held_account_waits(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        let bob = account!("bob");
        chain.new_account(bob)?;
        let carol = account!("carol");
        chain.new_account(carol)?;
        let dave = account!("dave");
        chain.new_account(dave)?;
        let owned = account!("bobowned");
        chain.new_account(owned)?;
        own(&chain, owned, bob)?;

        // Staged by carol and accepted by its sender, to be executed when
        // somebody asks.
        let staged = |sender: AccountNumber| -> Result<(u32, Checksum256), psibase::Error> {
            let id = Wrapper::push_from(&chain, carol)
                .propose(vec![Nft::Wrapper::pack_from(sender).mint(None)], false)
                .get()?;
            let txid = Wrapper::push(&chain).get_staged_tx(id).get()?.txid;
            Wrapper::push_from(&chain, sender)
                .accept(id, txid.clone())
                .get()?;
            Ok((id, txid))
        };
        let execute = |(id, txid): &(u32, Checksum256)| {
            Wrapper::push_from(&chain, carol).execute(*id, txid.clone())
        };

        for (sender, held) in [(alice, alice), (owned, bob)] {
            let waiting = staged(sender)?;
            hold(&chain, held)?;
            execute(&waiting).match_error(&format!("Authorization for {sender} failed"))?;
            Wrapper::push_from(&chain, dave)
                .reject(waiting.0, waiting.1.clone())
                .get()?;
            assert_eq!(get_nr_nfts(&chain, sender)?, 0);
            // (and one staged while the hold lasts is taken, and waits)
            let later = Wrapper::push_from(&chain, carol)
                .propose(vec![Nft::Wrapper::pack_from(sender).mint(None)], true)
                .get()?;
            assert_eq!(get_nr_nfts(&chain, sender)?, 0);
            release(&chain, held)?;
            execute(&waiting).get()?;
            assert_eq!(get_nr_nfts(&chain, sender)?, 1);
            let txid = Wrapper::push(&chain).get_staged_tx(later).get()?.txid;
            Wrapper::push_from(&chain, sender)
                .accept(later, txid)
                .get()?;
            assert_eq!(get_nr_nfts(&chain, sender)?, 2);
        }
        Ok(())
    }

    /// The calls of the accounts service a transaction's trace holds: who
    /// made each and its method, in the order they were made.
    fn calls_of_accounts(trace: &TransactionTrace) -> Vec<(AccountNumber, MethodNumber)> {
        fn within(trace: &ActionTrace, out: &mut Vec<(AccountNumber, MethodNumber)>) {
            if trace.action.service == Accounts::SERVICE {
                out.push((trace.action.sender, trace.action.method));
            }
            for inner in &trace.inner_traces {
                if let InnerTraceEnum::ActionTrace(inner) = &inner.inner {
                    within(inner, out);
                }
            }
        }
        let mut out = Vec::new();
        for action in &trace.action_traces {
            within(action, &mut out);
        }
        out
    }

    /// A TRANSFER ASKS THE ACCOUNTS SERVICE WHO DECIDES FOR ITS SENDER
    /// ONCE. Transact makes one call of the accounts service for the one
    /// action: `decider` where the transaction goes by a hash, `useTxSeq`
    /// (which answers the same) where it goes by the sender's sequence.
    /// Each reads the sender's one row; the hold is a bit of that row.
    ///
    /// Fault it catches: the hold asked about by a call of its own, or
    /// the decider asked again after `useTxSeq` gave it.
    #[psibase::test_case(packages("StagedTx", "Tokens"))]
    fn a_transfer_asks_the_accounts_service_once(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        use psibase::services::token_types::Precision;
        use Tokens::{Address, Terms, TransferFlags};
        let alice = account!("alice");
        chain.new_account(alice)?;
        let bob = account!("bob");
        chain.new_account(bob)?;
        let tokens = Tokens::Wrapper::push_from(&chain, alice);
        let token = tokens
            .create(Precision::new(2).unwrap(), 1000.into())
            .get()?;
        tokens.mint(token, 100.into(), "".into()).get()?;
        Tokens::Wrapper::push_from(&chain, bob)
            .accept(token)
            .get()?;
        let transfer = || {
            Tokens::Wrapper::pack_from(alice).transfer(
                token,
                Address::own(alice),
                Address::own(bob),
                1.into(),
                "".into(),
                vec![],
                TransferFlags::NONE,
                Terms::NONE,
            )
        };
        let asked =
            |sequenced: bool| -> Result<Vec<(AccountNumber, MethodNumber)>, psibase::Error> {
                let mut trx = Transaction {
                    actions: vec![transfer()],
                    ..Default::default()
                };
                if sequenced {
                    chain.fill_tapos_sequenced(&mut trx, chain.next_sequence(alice));
                } else {
                    chain.fill_tapos(&mut trx, 2);
                }
                let trace = chain.push(&SignedTransaction {
                    transaction: psio::pssz::Nested::new(&trx).unwrap(),
                    proofs: vec![],
                    subjectiveData: None,
                });
                chain.start_block();
                let calls = calls_of_accounts(&trace);
                ChainEmptyResult { trace }.get()?;
                Ok(calls)
            };
        let by_transact = |method: &str| (Transact::SERVICE, MethodNumber::from(method));

        assert_eq!(asked(false)?, vec![by_transact("decider")]);
        assert_eq!(asked(true)?, vec![by_transact("useTxSeq")]);
        Ok(())
    }

    #[psibase::test_case(packages("StagedTx"))]
    fn a_staged_transactions_updates_are_found_by_its_txid(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        let bob = account!("bob");
        chain.new_account(bob)?;

        let propose = |memo: u32| -> Result<(u32, Checksum256), psibase::Error> {
            let id = Wrapper::push_from(&chain, alice)
                .propose(
                    vec![Action {
                        sender: bob,
                        service: account!("nop"),
                        method: MethodNumber::from("nop"),
                        rawData: psio::to_pssz(&memo).into(),
                    }],
                    false,
                )
                .get()?;
            Ok((id, Wrapper::push(&chain).get_staged_tx(id).get()?.txid))
        };
        let (first_id, first) = propose(1)?;
        let (_, second) = propose(2)?;
        assert_ne!(first, second);
        Wrapper::push_from(&chain, bob)
            .accept(first_id, first)
            .get()?;
        chain.finish_block();

        let updates = |txid: &Checksum256| -> Vec<(String, String, String)> {
            let reply: serde_json::Value = chain
                .graphql(
                    Wrapper::SERVICE,
                    &format!(
                        r#"query {{ txidHistory(txid: "{}") {{ edges {{ node {{ txid actor eventType }} }} }} }}"#,
                        psio::to_hex(txid)
                    ),
                )
                .unwrap();
            assert!(reply["errors"].is_null(), "{reply}");
            reply["data"]["txidHistory"]["edges"]
                .as_array()
                .unwrap_or_else(|| panic!("{reply}"))
                .iter()
                .map(|edge| {
                    let text = |member: &str| edge["node"][member].as_str().unwrap().to_string();
                    (text("txid"), text("actor"), text("eventType"))
                })
                .collect()
        };
        let update = |txid: &Checksum256, actor: &str, event: &str| {
            (psio::to_hex(txid), actor.to_string(), event.to_string())
        };
        assert_eq!(
            updates(&first),
            vec![
                update(&first, "alice", "proposed"),
                update(&first, "alice", "accepted"),
                update(&first, "bob", "accepted"),
            ]
        );
        assert_eq!(
            updates(&second),
            vec![
                update(&second, "alice", "proposed"),
                update(&second, "alice", "accepted"),
            ]
        );
        assert_eq!(updates(&Checksum256::default()), vec![]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use psibase::services::accounts::{self, NewAccountMode, Wrapper as Accounts};
    use psibase::services::{auth_any, auth_delegate, producers};
    use psibase::{
        account, AccountNumber, Chain, Push, ServiceWrapper, SignedTransaction, Transaction,
    };

    #[psibase::test_case(packages("Credentials"))]
    fn package_installs(_chain: psibase::Chain) -> Result<(), psibase::Error> {
        Ok(())
    }

    /// The names a plugin or a page of the base system takes at its word:
    /// the accounts of the package BaseNames. Its block in the build file
    /// says, name by name, who takes it at its word.
    const HELD: [&str; 8] = [
        "config",
        "home",
        "explorer",
        "profiles",
        "branding",
        "packages",
        "supervisor",
        "invite",
    ];

    /// The shortest name the accounts service gives to an account that asks.
    const SHORTEST_GIVEN: usize = 8;

    const ORDINARY: AccountNumber = account!("alice");

    /// FAULT (gofractally/psibase#3442): a chain of the smallest set on
    /// which one of these names is free. A plugin lets a caller through
    /// unasked by the NAME of its account, and a page hands its tab to a
    /// name: whoever registers the name has the right. So each of them is
    /// an account from the boot on, the network's own (its auth service is
    /// auth-delg, and auth-delg names `root` its owner), and stays so
    /// whichever way another account asks for it.
    ///
    /// A name of 8 characters or more is refused because it is taken. A
    /// shorter one is refused before that, by the length rule; it is held
    /// all the same, so that a way past the length rule finds it taken.
    #[test]
    fn the_smallest_chain_holds_the_names_the_base_takes_at_its_word() {
        let chain = Chain::new();
        chain
            .boot_with(&Chain::test_registry(), &["Minimal".to_string()])
            .unwrap();
        chain.new_account(ORDINARY).unwrap();

        let is_the_networks = |name: AccountNumber| {
            let made = accounts::Wrapper::push(&chain).exists(name).get().unwrap();
            let auth = made.then(|| {
                accounts::Wrapper::push(&chain)
                    .getAuthOf(name)
                    .get()
                    .unwrap()
            });
            let owner = auth_delegate::Wrapper::push(&chain)
                .getOwner(name)
                .get()
                .unwrap();
            (made, auth, owner)
        };
        let held = (true, Some(auth_delegate::SERVICE), Some(producers::ROOT));
        let ask = |name: AccountNumber, mode: NewAccountMode| {
            accounts::Wrapper::push_from(&chain, ORDINARY).newAccount(name, auth_any::SERVICE, mode)
        };

        for spelled in HELD {
            let name: AccountNumber = spelled.parse().unwrap();
            assert_eq!(
                is_the_networks(name),
                held,
                "{spelled}: (an account, its auth service, its owner by auth-delg)"
            );

            if spelled.len() >= SHORTEST_GIVEN {
                ask(name, NewAccountMode::RequireNew)
                    .match_error("account already exists")
                    .unwrap();
                chain.start_block();
                assert_eq!(
                    ask(name, NewAccountMode::KeepExisting).get().unwrap(),
                    false,
                    "{spelled}"
                );
            } else {
                for mode in [NewAccountMode::RequireNew, NewAccountMode::KeepExisting] {
                    ask(name, mode)
                        .match_error("account name must be at least 8 characters")
                        .unwrap();
                    chain.start_block();
                }
            }
            chain.start_block();
            assert_eq!(
                is_the_networks(name),
                held,
                "{spelled}, after it was asked for"
            );
        }
    }

    /// The accounts of the billing service, of the wallet and of Nft.
    const LEFT_OUT: [&str; 3] = ["vserver", "tokens", "nft"];

    /// FAULT: the smallest set installing the billing service or the
    /// wallet again, by a line of its own or by a line of a package it
    /// names (a plugin that imports the billing plugin brings the package
    /// with it: the transaction plugin's and auth-sig's did). A chain of
    /// the smallest set has no account of these names, and an ordinary
    /// account's action is taken on it all the same: nothing is billed,
    /// and nothing is asked of a service that is not there.
    #[test]
    fn the_smallest_chain_has_no_billing_service_and_no_wallet() {
        let chain = Chain::new();
        chain
            .boot_with(&Chain::test_registry(), &["Minimal".to_string()])
            .unwrap();
        chain.new_account(ORDINARY).unwrap();

        for spelled in LEFT_OUT {
            let name: AccountNumber = spelled.parse().unwrap();
            assert!(
                !accounts::Wrapper::push(&chain).exists(name).get().unwrap(),
                "{spelled} is an account of a chain of the smallest set"
            );
        }

        let made = accounts::Wrapper::push_from(&chain, ORDINARY).newAccount(
            account!("ordinary2"),
            auth_any::SERVICE,
            NewAccountMode::RequireNew,
        );
        assert_eq!(made.get().unwrap(), true, "an ordinary account's action");
    }

    // A NAME GIVES NO RIGHT TO PREAPPROVE (gofractally/psibase#3441), on a
    // chain booted from packages, so against the `accounts` service a
    // chain runs. It is here because that service has no test crate in
    // Rust and this package names AccountsService among its dependencies;
    // the service's own test of the same is
    // packages/system/Accounts/test/src/Accounts-names-test.cpp.
    //
    // `preapproveAcc` frees a name from the rules `newAccount` holds an
    // ordinary name to (eight characters at least). FAULT: it took the call
    // from a sender NAMED `namemarket` as well as from the service itself,
    // and no package makes that account: it has ten characters, so
    // `newAccount` gives it to whoever asks first, and its holder made any
    // ordinary name of any length in two actions of one transaction.
    #[psibase::test_case(packages("Credentials"))]
    fn accounts_gives_no_short_name_through_an_account_named_namemarket(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let auth_any = account!("auth-any");
        let market = account!("namemarket");
        let short = account!("qzx");
        // An ordinary account: no package's, and nobody's but its own
        let alice = account!("alice");
        chain.new_account(alice)?;
        let new = |sender: AccountNumber, name: AccountNumber| {
            Accounts::push_from(&chain, sender).newAccount(
                name,
                auth_any,
                NewAccountMode::RequireNew,
            )
        };

        // It is refused a name of three characters
        assert_eq!(
            new(alice, short).trace.error_text().as_deref(),
            Some("account name must be at least 8 characters: qzx")
        );
        // and is given `namemarket`, as it is given any free name of ten
        assert!(new(alice, market).get()?);

        // The holder of that name preapproves nothing, so the short name
        // is not made by the action after it either
        let mut trx = Transaction {
            tapos: Default::default(),
            actions: vec![
                Accounts::pack_from(market).preapproveAcc(short),
                Accounts::pack_from(market).newAccount(short, auth_any, NewAccountMode::RequireNew),
            ],
            claims: vec![],
        };
        chain.fill_tapos(&mut trx, 2);
        let trace = chain.push(&SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: vec![],
            subjectiveData: None,
        });
        chain.start_block();
        // (one assertion, so that a failure says both: how the transaction
        // ended, and whether the short name has an account)
        let made = Accounts::push_from(&chain, alice).exists(short).get()?;
        assert_eq!(
            (trace.error_text().as_deref(), made),
            (Some("unauthorized"), false),
            "preapproveAcc and newAccount of a short name, as the account `namemarket`"
        );
        Ok(())
    }
}

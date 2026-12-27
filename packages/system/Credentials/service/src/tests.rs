#[cfg(test)]
mod tests {
    use psibase::services::accounts::{NewAccountMode, Wrapper as Accounts};
    use psibase::{account, AccountNumber, Push, ServiceWrapper, SignedTransaction, Transaction};

    #[psibase::test_case(packages("Credentials"))]
    fn package_installs(_chain: psibase::Chain) -> Result<(), psibase::Error> {
        Ok(())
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

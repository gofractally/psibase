#[cfg(test)]
mod tests {
    use psibase::services::accounts::{self, NewAccountMode};
    use psibase::services::{auth_any, auth_delegate, producers};
    use psibase::{account, AccountNumber, Chain, Push};

    #[psibase::test_case(packages("Credentials"))]
    fn package_installs(_chain: psibase::Chain) -> Result<(), psibase::Error> {
        Ok(())
    }

    /// The names a plugin or a page of the base system takes at its word:
    /// the accounts of the package BaseNames. Its block in the build file
    /// says, name by name, who takes it at its word.
    const HELD: [&str; 11] = [
        "config",
        "home",
        "explorer",
        "profiles",
        "branding",
        "packages",
        "supervisor",
        "www",
        "invite",
        "contacts",
        "cli",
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
}

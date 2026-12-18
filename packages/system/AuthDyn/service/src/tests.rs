#[cfg(test)]
mod tests {
    #[psibase::test_case(packages("AuthDyn"))]
    fn package_installs(_chain: psibase::Chain) -> Result<(), psibase::Error> {
        Ok(())
    }

    // FAULT: an account is put under a management with its manager's
    // authority where it set an owner (gofractally/psibase#2593).
    #[psibase::test_case(packages("AuthDyn"))]
    fn a_management_is_the_owners_to_name(chain: psibase::Chain) -> Result<(), psibase::Error> {
        use crate::Wrapper;
        use psibase::services::accounts;
        use psibase::*;
        let (alice, carol) = (account!("alice"), account!("carol"));
        chain.new_account(alice).unwrap();
        // carol's manager (auth-any) says yes to anything; she set an owner.
        chain.new_account(carol).unwrap();
        accounts::Wrapper::push_from(&chain, carol)
            .setOwner(account!("auth-any"))
            .get()?;
        chain.start_block();
        Wrapper::push_from(&chain, carol)
            .set_mgmt(carol, alice)
            .match_error("this action needs the authority of the owner of carol")?;
        Ok(())
    }
}

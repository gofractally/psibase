#[cfg(test)]
mod tests {
    use psibase::services::producers::Wrapper as Producers;
    use psibase::*;

    // The token and billing a private network starts with are the Genesis
    // package's, which this one brings in, and are tested there. What this
    // package adds is the cap on producers.
    #[psibase::test_case(packages("SingleProd"))]
    fn sets_up_private_network(chain: Chain) -> Result<(), Error> {
        assert_eq!(Producers::push(&chain).getMaxProds().get()?, 3);
        let token = services::virtual_server::Wrapper::push(&chain)
            .get_billing_token()
            .get()?;
        assert!(token.is_some(), "resource billing has no token");
        Ok(())
    }
}

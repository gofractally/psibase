#[cfg(test)]
mod tests {
    use psibase::*;

    // The token and billing a private network starts with are the Genesis
    // package's, which this one brings in, and are tested there: a chain
    // booted with this package has them.
    #[psibase::test_case(packages("SingleProd"))]
    fn sets_up_private_network(chain: Chain) -> Result<(), Error> {
        let token = services::virtual_server::Wrapper::push(&chain)
            .get_billing_token()
            .get()?;
        assert!(token.is_some(), "resource billing has no token");
        Ok(())
    }
}

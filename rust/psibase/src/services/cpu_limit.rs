#[crate::service(name = "cpu-limit", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    /// The clock of the transaction's run, which `transact` asks in
    /// subjective mode for the time it tells the billing service.
    ///
    /// The service sets no limit: a transaction's limits are
    /// `transact`'s (`transact::setTransactionLimits`).
    #[action]
    fn getCpuTime() -> psio::time::Duration<psio::time::Nanos> {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}

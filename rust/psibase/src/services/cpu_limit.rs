#[crate::service(name = "cpu-limit", dispatch = false, psibase_mod = "crate")]
#[allow(non_snake_case, unused_variables)]
mod service {
    /// A limit for the run of the transaction, in nanoseconds, or none
    /// (nothing is done). Taken from the service that bills (the one
    /// `transact::setBillingService` named), which so sets another limit
    /// than the default run limit `transact` armed for the transaction,
    /// and from nobody else (gofractally/psibase#3471).
    ///
    /// The limit acts only where a block is being produced.
    #[action]
    fn setCpuLimit(limit_ns: Option<u64>) {
        unimplemented!()
    }

    #[action]
    fn getCpuTime() -> psio::time::Duration<psio::time::Nanos> {
        unimplemented!()
    }
}

#[test]
fn verify_schema() {
    crate::assert_schema_matches_package::<Wrapper>();
}

//! The `cpu-limit` service: the clock of a transaction's run. The Rust
//! form of `../../src/CpuLimit.cpp`. Privileged, and called in subjective
//! mode by transact: the clock is not objective.
//!
//! IT SETS NO LIMIT. The limit of a transaction's run is `transact`'s:
//! it arms the default with the host call, takes another from the answer
//! of the billing service to `startTransaction`, and from that service's
//! call back (`transact::setTransactionLimits`) while the transaction's
//! actions run. The action `setCpuLimit` this service had, a second way
//! to the same setting which the billing service could take at any
//! time, is gone (gofractally/psibase#3478).

#[allow(non_snake_case)]
#[psibase::service(name = "cpu-limit")]
pub mod service {
    use psibase::*;
    use psio::time::{Duration, Nanos};

    const CLOCK_PROCESS_CPUTIME_ID: u32 = 2;

    #[action]
    fn getCpuTime() -> Duration<Nanos> {
        let mut time = 0u64;
        if unsafe { native_raw::clockTimeGet(CLOCK_PROCESS_CPUTIME_ID, &mut time) } != 0 {
            abort_message("clock_gettime")
        }
        Duration::from_ticks(time as i64)
    }
}

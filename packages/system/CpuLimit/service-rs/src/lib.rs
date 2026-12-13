//! The `cpu-limit` service: the transaction's CPU clock and its limit.
//! The Rust form of `../../src/CpuLimit.cpp`. Privileged, and called in
//! subjective mode by transact and virtual-server: the clock is not
//! objective.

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

    #[action]
    fn setCpuLimit(limit_ns: Option<u64>) {
        if get_sender() != account!("vserver") {
            abort_message("Unauthorized call to setCpuLimit")
        }
        if let Some(limit) = limit_ns {
            unsafe { native_raw::setMaxCpuTime(limit) }
        }
    }
}

//! The `cpu-limit` service: the transaction's CPU clock and its limit.
//! The Rust form of `../../src/CpuLimit.cpp`. Privileged, and called in
//! subjective mode by transact (the clock) and by the billing service
//! (the limit): the clock is not objective.

/// The row of `transact` that names the service that bills
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack)]
pub struct BillingService {
    pub service: psibase::AccountNumber,
}

#[allow(non_snake_case)]
#[psibase::service(name = "cpu-limit")]
pub mod service {
    use crate::BillingService;
    use psibase::*;
    use psio::time::{Duration, Nanos};

    const CLOCK_PROCESS_CPUTIME_ID: u32 = 2;
    const TRANSACT: AccountNumber = account!("transact");
    // The place of BillingServiceTable among transact's tables
    const TRANSACT_BILLING_SERVICE_TABLE: u16 = 1;

    #[action]
    fn getCpuTime() -> Duration<Nanos> {
        let mut time = 0u64;
        if unsafe { native_raw::clockTimeGet(CLOCK_PROCESS_CPUTIME_ID, &mut time) } != 0 {
            abort_message("clock_gettime")
        }
        Duration::from_ticks(time as i64)
    }

    // WHETHER `account` IS THE SERVICE THAT BILLS: the one `transact`'s
    // row names (`Transact::setBillingService`, which only `transact`'s
    // own authority calls). One row read, and no call. The row is
    // `transact`'s, so the node opens it: this service is privileged.
    fn bills(account: AccountNumber) -> bool {
        let base = KvHandle::open_direct(DbId::Service, &[], KvMode::Read);
        let key = psio::to_key(&(TRANSACT, TRANSACT_BILLING_SERVICE_TABLE, 0u8));
        kv_get_bytes(&base, &key)
            .and_then(|row| psio::from_pssz::<BillingService>(&row).ok())
            .is_some_and(|billing| billing.service == account)
    }

    // A limit for the run of the transaction, or none (nothing is done).
    //
    // TAKEN FROM THE SERVICE THAT BILLS, which may set another limit than
    // the default for the transaction it is asked about, AND FROM NOBODY
    // ELSE (gofractally/psibase#3471). No billing service's name is in
    // this code: which service bills is `transact`'s row. Not from
    // `transact` either: that arms the default run limit of every
    // transaction with the host call, itself, and the limit set last
    // holds.
    #[action]
    fn setCpuLimit(limit_ns: Option<u64>) {
        if !bills(get_sender()) {
            abort_message("Unauthorized call to setCpuLimit")
        }
        if let Some(limit) = limit_ns {
            unsafe { native_raw::setMaxCpuTime(limit) }
        }
    }
}

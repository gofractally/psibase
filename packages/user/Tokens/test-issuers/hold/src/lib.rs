//! TEST TRUSTEE: a service that holds funds of a token for others (an
//! escrow service in small). It has no rules of its own here: the tests
//! act as its account. What it is for is its QUERY SERVICE, `r-ti-hold`
//! at the sub-account `ti-hold+1`, which shows that a trustee's own query
//! service is answered by tokens as the trustee
//! (gofractally/psibase#2410).
#![allow(non_snake_case)]

#[psibase::service(name = "ti-hold")]
pub mod service {
    use psibase::services::tokens::{Address, Kind, Tag, Terms, TransferFlags, Wrapper as Tokens};
    use psibase::*;

    /// Nothing: the service exists to have an account and a query service.
    #[action]
    fn noop() {}

    /// THE CHAIN'S SEQUENCE TAKEN `n` TIMES IN A TIGHT LOOP, by a service
    /// that does nothing else: any service can. Answers the last number.
    /// For measuring how many numbers one block can be made to issue.
    #[action]
    fn spin(n: u32) -> u64 {
        let mut last = 0;
        for _ in 0..n {
            last = get_sequence();
        }
        last
    }

    /// THE CHEAPEST TRANSFER, `n` TIMES IN ONE ACTION: one unit of
    /// `token_id` back and forth between this service's own balance and a
    /// pocket of its own (`{ti-hold, ti-hold, 16}`), two rows that exist
    /// (the caller funds both first), with no memo and no data. Answers
    /// the number of the last transfer. For measuring how many numbers
    /// of the chain's sequence one block can be made to issue.
    #[action]
    fn churn(token_id: u32, n: u32) -> u64 {
        let me = get_service();
        let (own, pocket) = (
            Address::own(me),
            Address {
                trustee: me,
                beneficiary: me,
                kind: Kind(16),
                tag: Tag(0),
            },
        );
        let tokens = Tokens::call();
        let mut last = 0;
        for i in 0..n {
            let (from, to) = if i % 2 == 0 {
                (own, pocket)
            } else {
                (pocket, own)
            };
            last = tokens
                .transfer(
                    token_id,
                    from,
                    to,
                    1u64.into(),
                    Memo::new(String::new()).unwrap(),
                    Vec::new(),
                    TransferFlags::NONE,
                    Terms::NONE,
                )
                .0;
        }
        last
    }
}

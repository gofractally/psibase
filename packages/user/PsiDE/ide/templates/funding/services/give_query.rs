//! This query exports only public records. The client adds names and its own identity.
#[psibase::service(name = "give+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use give::tables::{CampaignTable, ReceiptTable};
    use give_core::{
        query::{Query, Read},
        Desk, GIVE, ISSUER, PAGE, PSI,
    };
    use psibase::services::{http_server, tokens};
    use psibase::*;

    struct Reader;
    impl Read for Reader {
        fn desk(&self) -> Desk {
            Desk {
                precision: tokens::Wrapper::call()
                    .getToken(PSI)
                    .filter(|info| info.issuer == ISSUER && (2..=8).contains(&info.precision))
                    .unwrap_or_else(|| abort_message("Native PSI unavailable"))
                    .precision,
                campaigns: CampaignTable::with_service(GIVE)
                    .get_index_pk()
                    .iter()
                    .rev()
                    .take(PAGE)
                    .map(|r| r.data)
                    .collect(),
                receipts: ReceiptTable::with_service(GIVE)
                    .get_index_pk()
                    .iter()
                    .rev()
                    .take(PAGE)
                    .map(|r| r.data)
                    .collect(),
            }
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if get_sender() != http_server::SERVICE {
            abort_message("only http-server may serve Give");
        }
        serve_pql(&request, &Query(Box::new(Reader))).or_else(|| serve_site(&request, "site"))
    }
}

//! This query exports only public records. The client adds names and its own identity.
#[psibase::service(name = "give+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use give::tables::*;
    use give_core::{
        query::{Query, Read},
        Campaign, Receipt, GIVE, ISSUER, PAGE, PSI,
    };
    use psibase::services::{http_server, tokens};
    use psibase::*;
    use std::rc::Rc;

    struct Reader(Option<AccountNumber>);
    impl Read for Reader {
        fn precision(&self) -> u8 {
            tokens::Wrapper::call()
                .getToken(PSI)
                .filter(|info| info.issuer == ISSUER && (2..=8).contains(&info.precision))
                .unwrap_or_else(|| abort_message("Native PSI unavailable"))
                .precision
        }
        fn campaigns(&self, before: u32, mine: bool, id: u32) -> Vec<Campaign> {
            let table = CampaignTable::with_service(GIVE);
            let last = before.checked_sub(1).unwrap_or(u32::MAX);
            if id != 0 {
                return table
                    .get_index_pk()
                    .get(&id)
                    .into_iter()
                    .filter(|r| id <= last && (!mine || Some(r.data.owner) == self.0))
                    .map(|r| r.data)
                    .collect();
            }
            if mine {
                let Some(user) = self.0 else {
                    return Vec::new();
                };
                table
                    .get_index_by_owner()
                    .range((user, 0)..=(user, last))
                    .rev()
                    .take(PAGE)
                    .map(|r| r.data)
                    .collect()
            } else {
                table
                    .get_index_pk()
                    .range(..=last)
                    .rev()
                    .take(PAGE)
                    .map(|r| r.data)
                    .collect()
            }
        }
        fn receipts(&self, before: u32, mine: bool) -> Vec<Receipt> {
            let table = ReceiptTable::with_service(GIVE);
            let last = before.checked_sub(1).unwrap_or(u32::MAX);
            if mine {
                let Some(user) = self.0 else {
                    return Vec::new();
                };
                table
                    .get_index_by_donor()
                    .range((user, 0)..=(user, last))
                    .rev()
                    .take(PAGE)
                    .map(|r| r.data)
                    .collect()
            } else {
                table
                    .get_index_pk()
                    .range(..=last)
                    .rev()
                    .take(PAGE)
                    .map(|r| r.data)
                    .collect()
            }
        }
        fn story(&self, id: u32) -> Option<String> {
            StoryTable::with_service(GIVE)
                .get_index_pk()
                .get(&id)
                .map(|r| r.text)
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
        if request.path() == "/pql"
            && LegacyCampaignTable::with_service(GIVE)
                .get_index_pk()
                .get(&1)
                .is_some()
        {
            abort_message("Migrate existing campaigns and receipt indexes before upgrading");
        }
        serve_pql(&request, &Query(Rc::new(Reader(user)))).or_else(|| serve_site(&request, "site"))
    }
}

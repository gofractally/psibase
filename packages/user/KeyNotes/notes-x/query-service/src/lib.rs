//! Key notes demonstration, app `notes-x`: its one query (pql) and its site.
//! An account reads its own inbox: sealed notes, opened only on its devices.

#[psibase::service(name = "notes-x+1", query = "Query")]
#[allow(non_snake_case)]
mod service {
    use notes_x::tables::NoteTable;
    use psibase::services::http_server;
    use psibase::*;

    const NOTES: AccountNumber = notes_x::SERVICE;
    type Answer<T> = Result<T, String>;

    #[derive(psio::GraphqlObject)]
    pub struct Note {
        pub n: u32,
        pub from: AccountNumber,
        /// The sealed bytes, hex.
        pub sealed: String,
    }

    struct Query {
        user: Option<AccountNumber>,
    }

    #[psio::graphql_object]
    impl Query {
        /// The signed-in account's notes, the newest 50, oldest first.
        fn inbox(&self, account: AccountNumber) -> Answer<Vec<Note>> {
            if self.user != Some(account) {
                return Err("permission denied: an inbox is read by its account".to_string());
            }
            let mut notes: Vec<Note> = NoteTable::with_service(NOTES)
                .get_index_pk()
                .range((account, 0)..=(account, u32::MAX))
                .rev()
                .take(50)
                .map(|row| Note {
                    n: row.n,
                    from: row.from,
                    sealed: psio::hex::to_hex_lower(&row.sealed),
                })
                .collect();
            notes.reverse();
            Ok(notes)
        }
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        assert_eq!(
            get_sender(),
            http_server::SERVICE,
            "permission denied: only 'http-server' may call serveSys"
        );
        let root = http_server::Wrapper::call().rootHost(request.host.clone());
        let root = root.to_string_lossy();
        let via_another_app = request
            .headers
            .iter()
            .any(|header| header.matches("X-Psibase-Via"));
        let user = (!via_another_app
            && request
                .host
                .eq_ignore_ascii_case(&format!("notes-x.{root}")))
        .then_some(user)
        .flatten();
        serve_pql(&request, &Query { user }).or_else(|| psibase::serve_site(&request, "site"))
    }
}

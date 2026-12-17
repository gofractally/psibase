//! TEST APP for `serve_site` (gofractally/psibase#2431, piece 4): an app
//! with a server of its own. It answers `/api` itself and serves every
//! other request from the folder of its files (in the `ipfs` service) that
//! IT names: the document root is a setting this service holds. Here the
//! setting is a row (`setFolder`); a service may as well write the folder
//! into its code, and then the pages change with `setCode`.
#![allow(non_snake_case)]

#[psibase::service_tables]
pub mod tables {
    /// The folder the pages are served from: one row.
    #[table(name = "DocRootTable", index = 0)]
    #[derive(
        Debug,
        Default,
        Clone,
        psio::PsszPack,
        psio::PsszUnpack,
        psio::PsszView,
        psio::ToPsszSchema,
        psio::JsonText,
        psio::Serde,
    )]
    pub struct DocRoot {
        pub folder: String,
    }
    impl DocRoot {
        #[primary_key]
        fn pk(&self) {}
    }
}

#[psibase::service(name = "site-app", tables = "tables")]
pub mod service {
    use crate::tables::*;
    use psibase::*;

    /// Names the folder of this app's files that its pages are served from.
    #[action]
    fn setFolder(folder: String) {
        if get_sender() != get_service() {
            abort_message("only the app sets its folder");
        }
        DocRootTable::new().put(&DocRoot { folder }).unwrap();
    }

    /// Keeps `bytes` at `path` of this app's own files and asks the store
    /// about what it kept, in this one action, as a service that takes
    /// bytes as an argument does (gofractally/psibase#2592). Answers the
    /// id `put` gave and what `stat` said of it and of `other`, in order
    /// ("<kind> <size> <tier>", or "none").
    #[action]
    fn keep(path: String, bytes: Vec<u8>, other: String) -> Vec<String> {
        let store = psibase::services::ipfs::Wrapper::call();
        let id = store.put(path, bytes, 0);
        let mut said = vec![id.clone()];
        for stat in store.stat(vec![id, other]) {
            said.push(match stat {
                Some(stat) => format!("{} {} {}", stat.kind, stat.size, stat.tier),
                None => "none".to_string(),
            });
        }
        said
    }

    #[action]
    #[allow(unused_variables)]
    fn serveSys(
        request: HttpRequest,
        socket: Option<i32>,
        user: Option<AccountNumber>,
    ) -> Option<HttpReply> {
        if request.path() == "/api" {
            return Some(HttpReply {
                status: 200,
                contentType: "text/plain".into(),
                body: b"the app's own answer".to_vec().into(),
                headers: Vec::new(),
            });
        }
        // An answer of its own with status 404: it is this app's answer (the http service sends it as it is).
        // Other answers of its own: each is sent as it is, whatever the folder holds.
        let own = |status: u16, headers: Vec<HttpHeader>| {
            Some(HttpReply {
                status,
                contentType: "text/plain".into(),
                body: Vec::new().into(),
                headers,
            })
        };
        let path: String = request.path().to_string();
        // A FILE OF THIS APP'S FOLDER IN A PERSON'S FILES, on this app's own
        // host (`serveAppFile`): `/avatar/<account>` is that account's
        // `apps/site-app/picture.png`; `/file/<app>/<account>/<path>` asks
        // in the name of `app` for any path (to try what is refused).
        if let Some(account) = path.strip_prefix("/avatar/") {
            let account = AccountNumber::from_exact(account).ok()?;
            return psibase::services::r_ipfs::Wrapper::call().serveAppFile(
                get_service(),
                account,
                "picture.png".into(),
                request,
            );
        }
        if let Some(rest) = path.strip_prefix("/file/") {
            let mut parts = rest.splitn(3, '/');
            let app = AccountNumber::from_exact(parts.next()?).ok()?;
            let account = AccountNumber::from_exact(parts.next()?).ok()?;
            let inner = parts.next()?.to_string();
            return psibase::services::r_ipfs::Wrapper::call()
                .serveAppFile(app, account, inner, request);
        }
        match &path[..] {
            "/api/moved" => return own(302, vec![HttpHeader::new("Location", "/api")]),
            "/api/empty" => return own(200, Vec::new()),
            "/api/same" => return own(304, vec![HttpHeader::new("ETag", "\"app\"")]),
            _ => {}
        }
        if request.path().starts_with("/api/") {
            return Some(HttpReply {
                status: 404,
                contentType: "application/json".into(),
                body: br#"{"error":"no such order"}"#.to_vec().into(),
                headers: Vec::new(),
            });
        }
        let folder = DocRootTable::read()
            .get_index_pk()
            .get(&())
            .map_or("site".to_string(), |row| row.folder);
        serve_site(&request, &folder)
    }
}

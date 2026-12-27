#[cfg(test)]
mod tests {
    use psibase::services::ipfs;
    use psibase::{account, Push};
    use serde_json::{json, Value};

    /// The landing page's one query, as its client plugin puts it.
    fn installed(chain: &psibase::Chain, accounts: &[&str]) -> Value {
        let fields: String = accounts
            .iter()
            .enumerate()
            .map(|(i, account)| format!(r#" a{i}: installed(account: "{account}")"#))
            .collect();
        chain
            .graphql::<Value>(crate::Wrapper::SERVICE, &format!("query {{{fields} }}"))
            .unwrap()
    }

    #[psibase::test_case(packages("Www"))]
    fn an_account_with_a_front_page_is_installed_and_no_other(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        // www itself has a front page; accounts is an account with no site;
        // contacts and favor are not on this chain at all.
        let answer = installed(&chain, &["www", "accounts", "contacts", "favor"]);
        assert_eq!(
            answer,
            json!({ "data": { "a0": true, "a1": false, "a2": false, "a3": false } })
        );
        Ok(())
    }

    #[psibase::test_case(packages("Www", "Contacts"))]
    fn an_app_installed_later_is_installed(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let answer = installed(&chain, &["contacts", "favor"]);
        assert_eq!(answer, json!({ "data": { "a0": true, "a1": false } }));
        Ok(())
    }

    /// PUBLISHES what `/site` of `who`'s files is now, with the actions a
    /// tool sends (`psibase::publish_actions`, in one transaction): the
    /// account's own code entry names that folder, then the file store
    /// follows the entry. A folder at `/site` is not the account's pages
    /// before that (gofractally/psibase#3374).
    fn publish_site(chain: &psibase::Chain, who: psibase::AccountNumber) {
        let at: Value = chain
            .graphql(
                ipfs::SERVICE,
                &format!(
                    r#"query {{ resolve(account: "{who}", folder: "", path: "/site") {{ handle }} }}"#
                ),
            )
            .unwrap();
        let id = at["data"]["resolve"]["handle"]
            .as_str()
            .and_then(psibase::files_format::Cid::parse)
            .expect("the account's files have a folder /site");
        let mut trx = psibase::Transaction {
            tapos: Default::default(),
            actions: psibase::publish_actions(who, &id).to_vec(),
            claims: vec![],
        };
        chain.fill_tapos(&mut trx, 2);
        let trace = chain.push(&psibase::SignedTransaction {
            transaction: psio::pssz::Nested::new(&trx).unwrap(),
            proofs: Default::default(),
            subjectiveData: None,
        });
        assert_eq!(trace.error_text(), None, "publishing the site of {who}");
        chain.finish_block();
    }

    /// Puts one file in `who`'s files as the folder at `path` holding it
    /// under `name`. (At `/site` that keeps a folder there and publishes
    /// nothing: `publish_site`.)
    fn put_folder(
        chain: &psibase::Chain,
        who: psibase::AccountNumber,
        path: &str,
        name: &str,
        bytes: &[u8],
    ) {
        let hash = ipfs_core::sha256(bytes);
        ipfs::Wrapper::push_from(chain, who)
            .putChunks(
                vec![ipfs::ChunkIn {
                    hash: hash.into(),
                    data: bytes.to_vec(),
                }],
                ipfs_core::OBJECTIVE,
            )
            .get()
            .unwrap();
        // (One chunk is the whole file: there are no nodes above it.)
        let (file, nodes) = ipfs_core::build_tree(&[(hash, bytes.len() as u32)]);
        assert!(nodes.is_empty());
        let folder = ipfs::Wrapper::push_from(chain, who)
            .putFolder(vec![ipfs::EntryIn {
                name: name.into(),
                id: file.to_string(),
            }])
            .get()
            .unwrap();
        ipfs::Wrapper::push_from(chain, who)
            .setPath(path.into(), folder)
            .get()
            .unwrap();
        chain.finish_block();
    }

    // (The file store is on every chain that has www: a package www
    // depends on brings the wallet, which keeps its site in Files,
    // gofractally/psibase#2443. A test chain installs no app's pages, so
    // neither the wallet nor the file store, whose own page is a folder of
    // its own files too, has a front page here.)
    #[psibase::test_case(packages("Www"))]
    fn an_app_whose_site_is_kept_in_files_is_installed(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let app = account!("fileapp");
        chain.new_account(app)?;
        assert_eq!(
            installed(&chain, &["fileapp", "ipfs"]),
            json!({ "data": { "a0": false, "a1": false } })
        );

        // Its front page is `index.html` of the folder it publishes;
        // `sites` has nothing of it. The folder at `/site` of its files is
        // not its pages until it is published.
        put_folder(
            &chain,
            app,
            "/site",
            "index.html",
            b"<!doctype html><p>an app</p>",
        );
        assert_eq!(
            installed(&chain, &["fileapp"]),
            json!({ "data": { "a0": false } }),
            "a folder at /site that is not published is nobody's front page"
        );
        publish_site(&chain, app);
        assert_eq!(
            installed(&chain, &["fileapp", "accounts"]),
            json!({ "data": { "a0": true, "a1": false } })
        );
        Ok(())
    }

    // The front page as a package carries it: compressed, named
    // `index.html.br`. The file store sends it only to a request that
    // takes Brotli (406 otherwise), so the question must take it.
    #[psibase::test_case(packages("Www"))]
    fn an_app_whose_front_page_is_stored_compressed_is_installed(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let app = account!("brapp");
        chain.new_account(app)?;
        put_folder(&chain, app, "/site", "about.txt", b"an app");
        publish_site(&chain, app);
        assert_eq!(
            installed(&chain, &["brapp"]),
            json!({ "data": { "a0": false } })
        );
        let page = "<!doctype html><p>an app, an app, an app</p>".repeat(40);
        let stored = ipfs_core::compress::compress(page.as_bytes(), 5);
        assert!(ipfs_core::compress::worth(
            page.len() as u64,
            stored.len() as u64
        ));
        let hash = ipfs_core::sha256(&stored);
        ipfs::Wrapper::push_from(&chain, app)
            .putChunks(
                vec![ipfs::ChunkIn {
                    hash: hash.into(),
                    data: stored.clone(),
                }],
                ipfs_core::OBJECTIVE,
            )
            .get()?;
        let (file, _) = ipfs_core::build_tree(&[(hash, stored.len() as u32)]);
        ipfs::Wrapper::push_from(&chain, app)
            .setPath("/site/index.html.br".into(), file.to_string())
            .get()?;
        chain.finish_block();
        // (the write made `/site` another folder: published again)
        publish_site(&chain, app);
        assert_eq!(
            asked(&chain, "brapp.psibase.io", "GET", "/index.html").status,
            406,
            "the page is stored compressed"
        );
        assert_eq!(
            installed(&chain, &["brapp"]),
            json!({ "data": { "a0": true } })
        );
        Ok(())
    }

    #[psibase::test_case(packages("Www"))]
    fn an_account_with_files_and_no_front_page_among_them_is_not_installed(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        assert_eq!(
            installed(&chain, &["alice"]),
            json!({ "data": { "a0": false } })
        );

        // Files that are not the folder `site`.
        let empty = ipfs::Wrapper::push_from(&chain, alice)
            .putFolder(Vec::new())
            .get()?;
        ipfs::Wrapper::push_from(&chain, alice)
            .setPath("/notes".into(), empty.clone())
            .get()?;
        chain.finish_block();
        assert_eq!(
            installed(&chain, &["alice"]),
            json!({ "data": { "a0": false } })
        );

        // The folder `site`, empty; then with a file that is not its front page.
        ipfs::Wrapper::push_from(&chain, alice)
            .setPath("/site".into(), empty)
            .get()?;
        chain.finish_block();
        publish_site(&chain, alice);
        assert_eq!(
            installed(&chain, &["alice"]),
            json!({ "data": { "a0": false } })
        );
        put_folder(&chain, alice, "/site", "readme.txt", b"no front page here");
        publish_site(&chain, alice);
        assert_eq!(
            installed(&chain, &["alice"]),
            json!({ "data": { "a0": false } })
        );

        // A front page in another folder is not a site's.
        put_folder(
            &chain,
            alice,
            "/notes",
            "index.html",
            b"<p>not the site</p>",
        );
        assert_eq!(
            installed(&chain, &["alice"]),
            json!({ "data": { "a0": false } })
        );
        Ok(())
    }
    // THE REDIRECTS OF THE HTTP SERVICE (they are tested here because the
    // front page is this package's: the bare root host leads to `www`).

    fn asked(chain: &psibase::Chain, host: &str, method: &str, target: &str) -> psibase::HttpReply {
        chain
            .http(&psibase::HttpRequest {
                host: host.into(),
                method: method.into(),
                target: target.into(),
                contentType: "".into(),
                body: <Vec<u8>>::new().into(),
                headers: Vec::new(),
            })
            .unwrap()
    }
    fn header(reply: &psibase::HttpReply, name: &str) -> Vec<String> {
        reply
            .headers
            .iter()
            .filter(|h| h.matches(name))
            .map(|h| h.value.to_string_lossy().into_owned())
            .collect()
    }
    /// Temporary and not kept, to `to`'s host with the path and query asked.
    fn assert_redirected(reply: &psibase::HttpReply, to: &str, target: &str, what: &str) {
        assert_eq!(reply.status, 307, "{what}: status");
        assert_eq!(
            header(reply, "Cache-Control"),
            vec!["no-store"],
            "{what}: Cache-Control"
        );
        let location = header(reply, "Location");
        assert_eq!(location.len(), 1, "{what}: one Location");
        assert!(
            location[0].ends_with(&format!("//{to}.psibase.io{target}")),
            "{what}: Location is {}",
            location[0]
        );
    }

    #[psibase::test_case(packages("Www"))]
    fn a_host_with_a_redirect_row_is_redirected_temporarily_and_a_changed_row_is_seen_at_once(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        use psibase::services::http_server;
        let (old, a, b) = (account!("oldname"), account!("appa"), account!("appb"));
        for account in [old, a, b] {
            chain.new_account(account)?;
        }
        http_server::Wrapper::push_from(&chain, old)
            .setRedirect(a)
            .get()?;
        chain.finish_block();

        // The path and the query are kept; GET, HEAD and POST alike (307
        // keeps the method); `/common/...` too: the row comes first.
        assert_redirected(
            &asked(&chain, "oldname.psibase.io", "GET", "/x/y?q=1&r=2"),
            "appa",
            "/x/y?q=1&r=2",
            "GET",
        );
        assert_redirected(
            &asked(&chain, "oldname.psibase.io", "HEAD", "/"),
            "appa",
            "/",
            "HEAD",
        );
        assert_redirected(
            &asked(&chain, "oldname.psibase.io", "POST", "/graphql"),
            "appa",
            "/graphql",
            "POST",
        );
        assert_redirected(
            &asked(&chain, "oldname.psibase.io", "GET", "/common/chainid"),
            "appa",
            "/common/chainid",
            "/common",
        );

        // The row is changed: the next request goes to the new place.
        http_server::Wrapper::push_from(&chain, old)
            .setRedirect(b)
            .get()?;
        chain.finish_block();
        assert_redirected(
            &asked(&chain, "oldname.psibase.io", "GET", "/x?y=1"),
            "appb",
            "/x?y=1",
            "after the row changed",
        );

        // The row is cleared: the host answers for itself again (it has
        // nothing: not a redirect).
        http_server::Wrapper::push_from(&chain, old)
            .clearRedirect()
            .get()?;
        chain.finish_block();
        let reply = asked(&chain, "oldname.psibase.io", "GET", "/common/chainid");
        assert_eq!(reply.status, 200, "after the row was cleared");
        assert!(header(&reply, "Location").is_empty());
        Ok(())
    }

    #[psibase::test_case(packages("Www"))]
    fn the_bare_root_host_is_redirected_temporarily_to_the_front_page_and_a_new_front_page_is_seen_at_once(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        use psibase::services::http_server;
        // Until one is set, the front page is `www`.
        assert_redirected(
            &asked(&chain, "psibase.io", "GET", "/"),
            "www",
            "/",
            "the root host",
        );
        assert_redirected(
            &asked(&chain, "psibase.io", "GET", "/a/b?c=d"),
            "www",
            "/a/b?c=d",
            "the root host, a path",
        );

        // The network chooses another (only the http service may).
        let front = account!("frontapp");
        chain.new_account(front)?;
        http_server::Wrapper::push_from(&chain, http_server::SERVICE)
            .setFrontPage(front)
            .get()?;
        chain.finish_block();
        assert_redirected(
            &asked(&chain, "psibase.io", "GET", "/a/b?c=d"),
            "frontapp",
            "/a/b?c=d",
            "after the front page changed",
        );
        Ok(())
    }

    // WWW IS AN ACCOUNT WHOSE SITE IS KEPT IN FILES, as any account's is:
    // the folder `site` of its files, served to a visitor who is not signed
    // in. Nothing of it is in `sites`.

    /// A file of a site, asked as a browser asks (a site in Files is kept
    /// compressed, and is answered to who accepts that).
    fn browsed(chain: &psibase::Chain, host: &str, target: &str) -> psibase::HttpReply {
        chain
            .http(&psibase::HttpRequest {
                host: host.into(),
                method: "GET".into(),
                target: target.into(),
                contentType: "".into(),
                body: <Vec<u8>>::new().into(),
                headers: vec![psibase::HttpHeader::new("Accept-Encoding", "gzip, br")],
            })
            .unwrap()
    }
    /// The landing page's front page, from Files (which says the folder's
    /// id with what it serves).
    fn assert_landing_page(page: &psibase::HttpReply) {
        assert_eq!(page.status, 200, "the front page");
        assert_eq!(page.contentType, "text/html", "the front page's type");
        assert_eq!(
            header(page, "Psibase-Site-Version").len(),
            1,
            "answered by Files"
        );
    }

    /// What `sites` holds of `account`: its file rows, and its settings.
    fn in_sites(chain: &psibase::Chain, account: &str) -> Value {
        chain
            .graphql::<Value>(
                account!("sites"),
                &format!(
                    r#"query {{ getContent(account: "{account}", first: 100) {{ edges {{ node {{ path }} }} }} getConfig(account: "{account}") {{ spa globalCsp proxy }} }}"#
                ),
            )
            .unwrap()
    }

    #[psibase::test_case(packages("Www"))]
    fn the_landing_page_is_served_from_files_with_its_policy_and_sites_holds_nothing_of_www(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        // Nobody is signed in.
        let page = browsed(&chain, "www.psibase.io", "/");
        assert_landing_page(&page);
        // The policy is the file `_csp` of the site, word for word, with
        // the network's host where the file says `{{root}}`.
        let policy = include_str!("../../site-settings/_csp")
            .trim_end()
            .replace("{{root}}", "psibase.io");
        assert_eq!(
            header(&page, "Content-Security-Policy"),
            vec![policy],
            "the policy"
        );
        // The file itself is a setting, not a page of the site.
        assert_eq!(
            browsed(&chain, "www.psibase.io", "/_csp").status,
            404,
            "the policy file is not served"
        );
        // The client plugin and the terminal view are files of the site.
        for path in [
            "/client/client-plugin.wasm",
            "/cli/cli.wasm",
            "/signing.html",
        ] {
            assert_eq!(
                browsed(&chain, "www.psibase.io", path).status,
                200,
                "{path}"
            );
        }

        // `sites` has no file and no setting of www's.
        assert_eq!(
            in_sites(&chain, "www"),
            json!({ "data": {
                "getContent": { "edges": [] },
                "getConfig": { "spa": false, "globalCsp": "", "proxy": "" },
            } })
        );
        Ok(())
    }

    // THE HOST OF THE NETWORK'S NAME (this package names the network
    // `network`): the http service's own redirect to www's host, with the
    // path and the query. `sites` has no part in it: the name's account has
    // no proxy there and no file.
    #[psibase::test_case(packages("Www"))]
    fn the_host_of_the_networks_name_leads_to_the_landing_page_without_sites(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let reply = asked(&chain, "network.psibase.io", "GET", "/signing.html?case=1");
        assert_redirected(&reply, "www", "/signing.html?case=1", "the network's name");
        assert_redirected(
            &asked(&chain, "network.psibase.io", "GET", "/"),
            "www",
            "/",
            "the network's name, its front page",
        );
        // Followed, it is the landing page.
        assert_landing_page(&browsed(&chain, "www.psibase.io", "/"));

        assert_eq!(
            in_sites(&chain, "network"),
            json!({ "data": {
                "getContent": { "edges": [] },
                "getConfig": { "spa": false, "globalCsp": "", "proxy": "" },
            } })
        );
        Ok(())
    }
}

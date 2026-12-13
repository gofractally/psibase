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
        // contacts and exchange are not on this chain at all.
        let answer = installed(&chain, &["www", "accounts", "contacts", "exchange"]);
        assert_eq!(
            answer,
            json!({ "data": { "a0": true, "a1": false, "a2": false, "a3": false } })
        );
        Ok(())
    }

    #[psibase::test_case(packages("Www", "Contacts"))]
    fn an_app_installed_later_is_installed(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let answer = installed(&chain, &["contacts", "exchange"]);
        assert_eq!(answer, json!({ "data": { "a0": true, "a1": false } }));
        Ok(())
    }

    /// Puts one file in `who`'s files as the folder at `path` holding it
    /// under `name`: what a client that publishes a site does.
    fn publish(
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
    // the wallet has no front page here; the file store's own is in `sites`.)
    #[psibase::test_case(packages("Www"))]
    fn an_app_whose_site_is_kept_in_files_is_installed(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let app = account!("fileapp");
        chain.new_account(app)?;
        assert_eq!(
            installed(&chain, &["fileapp", "ipfs"]),
            json!({ "data": { "a0": false, "a1": true } })
        );

        // Its front page is `site/index.html` of its files; `sites` has nothing of it.
        publish(
            &chain,
            app,
            "/site",
            "index.html",
            b"<!doctype html><p>an app</p>",
        );
        assert_eq!(
            installed(&chain, &["fileapp", "accounts"]),
            json!({ "data": { "a0": true, "a1": false } })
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
        assert_eq!(
            installed(&chain, &["alice"]),
            json!({ "data": { "a0": false } })
        );
        publish(&chain, alice, "/site", "readme.txt", b"no front page here");
        assert_eq!(
            installed(&chain, &["alice"]),
            json!({ "data": { "a0": false } })
        );

        // A front page in another folder is not a site's.
        publish(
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
}

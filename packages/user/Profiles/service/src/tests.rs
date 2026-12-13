#[cfg(test)]
mod tests {
    use psibase::*;

    const SERVICE: AccountNumber = account!("profiles");

    #[psibase::test_case(packages("Profiles"))]
    fn package_installs(_chain: psibase::Chain) -> Result<(), psibase::Error> {
        Ok(())
    }

    /// One request of the pql doors: the reply's bytes.
    fn pql_door(chain: &Chain, post: psio::graphql::Post) -> Result<Vec<u8>, String> {
        let reply = match post {
            psio::graphql::Post::Schema => chain.get(SERVICE, "/pql-schema"),
            psio::graphql::Post::Query(body) => chain.post(
                SERVICE,
                "/pql",
                HttpBody {
                    contentType: "application/octet-stream".into(),
                    body: body.to_vec().into(),
                },
            ),
        }
        .map_err(|error| error.to_string())?;
        if reply.status != 200 {
            return Err(format!(
                "status {}: {}",
                reply.status,
                String::from_utf8_lossy(&reply.body)
            ));
        }
        Ok(reply.body.to_vec())
    }

    /// A query sent as pql, the only form the service takes (psio's client
    /// compiles the text against the schema the service publishes and reads
    /// the pssz answer); and the same text POSTed to `/graphql`, which the
    /// node's virtual door answers by asking `/pql`. The two replies must
    /// be the same, word for word.
    fn asked_both_ways(chain: &Chain, query: &str) -> serde_json::Value {
        let handlers = psibase::schema_handlers();
        let answer = psio::graphql::Client::plain_json()
            .graphql::<String>(
                query,
                &psio::graphql::Variables::new(),
                Some(&handlers),
                |post| pql_door(chain, post),
            )
            .unwrap_or_else(|error| panic!("{query}: {error}"));
        let compiled: serde_json::Value = serde_json::from_str(&answer)
            .unwrap_or_else(|error| panic!("{query}: {error}: {answer}"));
        let as_text: serde_json::Value = chain
            .graphql(SERVICE, query)
            .unwrap_or_else(|error| panic!("{query}: {error}"));
        assert_eq!(as_text, compiled, "{query}");
        compiled
    }

    /// The service answers pql and nothing else: what its client plugin
    /// asks is answered from `/pql`, and the same text sent to `/graphql`
    /// gets the same answer through the node's virtual door. The service
    /// has no GraphQL code of its own.
    #[psibase::test_case(packages("Profiles"))]
    fn the_query_is_answered_as_pql_and_as_text_through_the_node(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        assert!(
            chain
                .kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("http+2")))
                .unwrap()
                .is_some_and(|row| row.codeHash != [0u8; 32]),
            "this test needs an http package with the virtual /graphql (http+2)"
        );
        // The client plugin's query, as it writes it: nobody has a profile
        // until they set one.
        let asked = r#"query { profile(account: "alice") { displayName bio } }"#;
        let none = asked_both_ways(&chain, asked);
        assert!(
            none.get("errors").is_none() && none["data"]["profile"].is_null(),
            "{none}"
        );
        crate::Wrapper::push_from(&chain, alice)
            .setProfile("Alice".into(), "Builds things".into())
            .get()?;
        chain.finish_block();
        chain.start_block();
        let some = asked_both_ways(&chain, asked);
        assert_eq!(
            some,
            serde_json::json!({ "data": { "profile": { "displayName": "Alice", "bio": "Builds things" } } })
        );
        let whole = asked_both_ways(
            &chain,
            r#"{ profile(account: "alice") { account displayName bio } other: profile(account: "nobody") { account } }"#,
        );
        assert_eq!(
            whole["data"],
            serde_json::json!({ "profile": { "account": "alice", "displayName": "Alice", "bio": "Builds things" }, "other": null })
        );

        // The doors: the schema and pql, and nothing of GraphQL of its own.
        let schema = chain.get(SERVICE, "/pql-schema")?;
        assert_eq!(
            (schema.status, schema.contentType.as_str()),
            (200, "application/octet-stream")
        );
        let sdl = String::from_utf8_lossy(&chain.get(SERVICE, "/graphql")?.body).to_string();
        assert!(sdl.contains("profile("), "{sdl}");
        let graphiql = chain.get(SERVICE, "/graphiql.html")?;
        assert!(
            graphiql.status != 200 || !String::from_utf8_lossy(&graphiql.body).contains("GraphiQL"),
            "no GraphiQL page is served"
        );
        let bad = asked_both_ways(&chain, r#"{ profile(account: "Not An Account") { bio } }"#);
        assert!(
            bad.get("data").is_none() && bad["errors"][0]["message"].is_string(),
            "{bad}"
        );
        Ok(())
    }

    /// WHETHER AN ACCOUNT HAS A PICTURE IS ASKED AS DATA, before the picture
    /// is asked for. A new account has none, and the picture's address
    /// (`/avatar/<account>`) then answers "not found": a page that asked it
    /// for each account it showed logged an error for each (seen 2026-12-10
    /// in the Wallet and in Forum). `avatar(account)` is the picture's path
    /// on this service's site, or empty; it follows `uploadAvatar` and
    /// `removeAvatar`, and needs no profile to have been set.
    #[psibase::test_case(packages("Profiles"))]
    fn whether_an_account_has_a_picture_is_answered_as_data(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, bob) = (account!("alice"), account!("bob"));
        chain.new_account(alice)?;
        chain.new_account(bob)?;
        let asked =
            r#"query { profile(account: "alice") { displayName bio } avatar(account: "alice") }"#;
        let picture = |chain: &Chain| asked_both_ways(chain, asked)["data"]["avatar"].clone();
        let served = |chain: &Chain, account: &str| {
            chain
                .get(SERVICE, &format!("/avatar/{account}"))
                .map(|reply| reply.status)
                .unwrap_or(0)
        };
        // None yet: the answer is empty, and it is the address that would say "not found".
        assert_eq!(picture(&chain), "");
        assert_eq!(served(&chain, "alice"), 404);
        // (A PNG's first bytes; the service takes the type it is told.)
        let png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        crate::Wrapper::push_from(&chain, alice)
            .uploadAvatar(png, psibase::image_content_type::PNG)
            .get()?;
        chain.finish_block();
        chain.start_block();
        assert_eq!(picture(&chain), "/avatar/alice");
        assert_eq!(served(&chain, "alice"), 200);
        // Another account's is its own.
        assert_eq!(
            asked_both_ways(&chain, r#"{ avatar(account: "bob") }"#)["data"]["avatar"],
            ""
        );
        assert_eq!(served(&chain, "bob"), 404);
        crate::Wrapper::push_from(&chain, alice)
            .removeAvatar()
            .get()?;
        chain.finish_block();
        chain.start_block();
        assert_eq!(picture(&chain), "");
        Ok(())
    }

    /// THE PREFERRED PROVIDER (a node's origin) is the account's own word,
    /// kept in a table of its own: said, read as data, changed, taken back;
    /// one account's is not another's; what is not an origin is refused.
    #[psibase::test_case(packages("Profiles"))]
    fn an_account_names_its_preferred_provider(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, bob) = (account!("alice"), account!("bob"));
        chain.new_account(alice)?;
        chain.new_account(bob)?;
        let asked = r#"query { provider(account: "alice") }"#;
        let provider = |chain: &Chain, of: &str| {
            asked_both_ways(chain, &format!(r#"query {{ provider(account: "{of}") }}"#))["data"]
                ["provider"]
                .clone()
        };
        // None said: empty, with or without a profile.
        assert_eq!(
            asked_both_ways(&chain, asked),
            serde_json::json!({ "data": { "provider": "" } })
        );
        crate::Wrapper::push_from(&chain, alice)
            .setProvider("https://node.example".into())
            .get()?;
        chain.finish_block();
        chain.start_block();
        assert_eq!(provider(&chain, "alice"), "https://node.example");
        // Bob's word is bob's: alice's stays, and there is no way to say another's.
        crate::Wrapper::push_from(&chain, bob)
            .setProvider("http://psichat.localhost:8380".into())
            .get()?;
        chain.finish_block();
        chain.start_block();
        assert_eq!(provider(&chain, "alice"), "https://node.example");
        assert_eq!(provider(&chain, "bob"), "http://psichat.localhost:8380");
        // What is not a node's origin is refused, and changes nothing.
        let long = format!("https://{}.example", "a".repeat(crate::MAX_PROVIDER));
        for bad in [
            "node.example",
            "ftp://node.example",
            "https://node.example/",
            "https://node.example/path",
            "https://node.example?x=1",
            "https://user:pw@node.example",
            "https://user@node.example",
            "https://Node.example",
            "https://",
            "https://node.example:",
            "https://node.example:99999",
            "https://node..example",
            " https://node.example",
            "https://node.example#f",
            long.as_str(),
        ] {
            assert!(!crate::valid_provider(bad), "{bad}");
            assert!(
                crate::Wrapper::push_from(&chain, alice)
                    .setProvider(bad.into())
                    .get()
                    .is_err(),
                "{bad}"
            );
        }
        for good in [
            "https://node.example",
            "http://psichat.localhost:8380",
            "https://a-b.c1.example:443",
            "http://127.0.0.1:8080",
            "http://[::1]:8080",
            "https://[2001:db8::1]",
        ] {
            assert!(crate::valid_provider(good), "{good}");
        }
        chain.finish_block();
        chain.start_block();
        assert_eq!(provider(&chain, "alice"), "https://node.example");
        // Taken back: the row is gone.
        crate::Wrapper::push_from(&chain, alice)
            .setProvider(String::new())
            .get()?;
        chain.finish_block();
        chain.start_block();
        assert_eq!(provider(&chain, "alice"), "");
        assert_eq!(provider(&chain, "bob"), "http://psichat.localhost:8380");
        Ok(())
    }

    /// THE STORED PROFILE ROW IS WHAT IT WAS BEFORE THE PROVIDER. The
    /// provider is in a table of its own (index 1); `Profile` (index 0) has
    /// the same three members, and a row of it holds exactly their packed
    /// bytes: written here as raw bytes of that layout, by no code of this
    /// service (as a row a deployed service wrote is), it reads through the
    /// action and the query, before and after the account names a provider,
    /// and naming one changes none of its bytes.
    #[psibase::test_case(packages("Profiles"))]
    fn a_profile_row_from_before_the_provider_still_reads(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        use crate::tables::Profile;
        let alice = account!("alice");
        chain.new_account(alice)?;
        crate::Wrapper::push_from(&chain, alice)
            .setProfile("Alice".into(), "Builds things".into())
            .get()?;
        chain.finish_block();
        chain.start_block();
        // The layout of before: (account, display_name, bio) and nothing else.
        let before = psio::to_pssz(&(alice, "Alice".to_string(), "Builds things".to_string()));
        assert_eq!(
            psio::to_pssz(&Profile {
                account: alice,
                display_name: "Alice".into(),
                bio: "Builds things".into()
            }),
            before
        );
        let read = |chain: &Chain| {
            crate::Wrapper::push(chain)
                .getProfile(alice)
                .get()
                .unwrap()
                .map(|row| psio::to_pssz(&row))
        };
        assert_eq!(read(&chain), Some(before.clone()));
        crate::Wrapper::push_from(&chain, alice)
            .setProvider("https://node.example".into())
            .get()?;
        chain.finish_block();
        chain.start_block();
        assert_eq!(read(&chain), Some(before));
        let whole = asked_both_ways(
            &chain,
            r#"{ profile(account: "alice") { account displayName bio } provider(account: "alice") }"#,
        );
        assert_eq!(
            whole["data"],
            serde_json::json!({ "profile": { "account": "alice", "displayName": "Alice", "bio": "Builds things" }, "provider": "https://node.example" })
        );
        Ok(())
    }
}

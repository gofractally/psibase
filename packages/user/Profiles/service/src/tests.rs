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
            psio::graphql::Post::Query(body) => chain.post(SERVICE, "/pql", HttpBody { contentType: "application/octet-stream".into(), body: body.to_vec().into() }),
        }
        .map_err(|error| error.to_string())?;
        if reply.status != 200 {
            return Err(format!("status {}: {}", reply.status, String::from_utf8_lossy(&reply.body)));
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
            .graphql::<String>(query, &psio::graphql::Variables::new(), Some(&handlers), |post| pql_door(chain, post))
            .unwrap_or_else(|error| panic!("{query}: {error}"));
        let compiled: serde_json::Value = serde_json::from_str(&answer).unwrap_or_else(|error| panic!("{query}: {error}: {answer}"));
        let as_text: serde_json::Value = chain.graphql(SERVICE, query).unwrap_or_else(|error| panic!("{query}: {error}"));
        assert_eq!(as_text, compiled, "{query}");
        compiled
    }

    /// The service answers pql and nothing else: what its client plugin
    /// asks is answered from `/pql`, and the same text sent to `/graphql`
    /// gets the same answer through the node's virtual door. The service
    /// has no GraphQL code of its own.
    #[psibase::test_case(packages("Profiles"))]
    fn the_query_is_answered_as_pql_and_as_text_through_the_node(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        assert!(
            chain.kv_get::<CodeRow, _>(CodeRow::DB, &psibase::code_key(account!("http+2"))).unwrap().is_some_and(|row| row.codeHash != [0u8; 32]),
            "this test needs an http package with the virtual /graphql (http+2)"
        );
        // The client plugin's query, as it writes it: nobody has a profile
        // until they set one.
        let asked = r#"query { profile(account: "alice") { displayName bio } }"#;
        let none = asked_both_ways(&chain, asked);
        assert!(none.get("errors").is_none() && none["data"]["profile"].is_null(), "{none}");
        crate::Wrapper::push_from(&chain, alice).setProfile("Alice".into(), "Builds things".into()).get()?;
        chain.finish_block();
        chain.start_block();
        let some = asked_both_ways(&chain, asked);
        assert_eq!(some, serde_json::json!({ "data": { "profile": { "displayName": "Alice", "bio": "Builds things" } } }));
        let whole = asked_both_ways(&chain, r#"{ profile(account: "alice") { account displayName bio } other: profile(account: "nobody") { account } }"#);
        assert_eq!(whole["data"], serde_json::json!({ "profile": { "account": "alice", "displayName": "Alice", "bio": "Builds things" }, "other": null }));

        // The doors: the schema and pql, and nothing of GraphQL of its own.
        let schema = chain.get(SERVICE, "/pql-schema")?;
        assert_eq!((schema.status, schema.contentType.as_str()), (200, "application/octet-stream"));
        let sdl = String::from_utf8_lossy(&chain.get(SERVICE, "/graphql")?.body).to_string();
        assert!(sdl.contains("profile("), "{sdl}");
        let graphiql = chain.get(SERVICE, "/graphiql.html")?;
        assert!(graphiql.status != 200 || !String::from_utf8_lossy(&graphiql.body).contains("GraphiQL"), "no GraphiQL page is served");
        let bad = asked_both_ways(&chain, r#"{ profile(account: "Not An Account") { bio } }"#);
        assert!(bad.get("data").is_none() && bad["errors"][0]["message"].is_string(), "{bad}");
        Ok(())
    }

    // ---- an account's picture (gofractally/psibase#2524) ----
    //
    // A picture is a file of the person's OWN files, at one fixed path
    // (`/apps/profiles/avatar`): written by the person's own account,
    // under the grant it gave this app in the file store. This service
    // keeps nothing of it. Its query service answers `/avatar/<account>`
    // by reading that file, and only where its bytes are a picture.

    const HOST: &str = "profiles.psibase.io";
    const QUOTA: u64 = 128 * 1024;
    /// A PNG by its first bytes (nothing here or in the service decodes one).
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR and the rest";
    const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF and the rest";
    const WEBP: &[u8] = b"RIFF\x24\0\0\0WEBPVP8 and the rest";
    const GIF: &[u8] = b"GIF89a\x01\0\x01\0 and the rest";
    const SVG: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>";
    const HTML: &[u8] = b"<!doctype html><html><body><script>document.title='ran'</script></body></html>";

    fn header(reply: &HttpReply, name: &str) -> String {
        reply.headers.iter().find(|h| h.matches(name)).map(|h| h.value.to_string_lossy().to_string()).unwrap_or_default()
    }

    fn asked(chain: &Chain, method: &str, target: &str, headers: Vec<HttpHeader>) -> HttpReply {
        chain.http(&HttpRequest { host: HOST.into(), method: method.into(), target: target.into(), contentType: "".into(), body: Vec::new().into(), headers }).unwrap()
    }

    fn picture_of(chain: &Chain, account: &str) -> HttpReply {
        asked(chain, "GET", &format!("/avatar/{account}"), vec![])
    }

    /// The bytes stored as one chunk by `who`, as the Files plugin stores a
    /// file of an app's folder; its content id.
    fn stored(chain: &Chain, who: AccountNumber, bytes: &[u8]) -> String {
        let hash = ipfs_core::sha256(bytes);
        ipfs::Wrapper::push_from(chain, who).putChunks(vec![ipfs::ChunkIn { hash, data: bytes.to_vec() }], ipfs_core::OBJECTIVE).get().unwrap();
        ipfs_core::Cid::raw(hash).to_string()
    }

    /// What the Files plugin sends for `app_write("avatar", bytes)`: the
    /// person's own `setAppPath`. Why it was refused; "" if it was not.
    fn put_picture(chain: &Chain, who: AccountNumber, bytes: &[u8]) -> String {
        let id = stored(chain, who, bytes);
        let refused = ipfs::Wrapper::push_from(chain, who).setAppPath(SERVICE, "avatar".into(), id).trace.error_text().unwrap_or_default();
        chain.finish_block();
        chain.start_block();
        refused
    }

    fn says(chain: &Chain, account: &str) -> serde_json::Value {
        asked_both_ways(chain, &format!(r#"{{ avatar(account: "{account}") }}"#))["data"]["avatar"].clone()
    }

    /// WHETHER AN ACCOUNT HAS A PICTURE IS ASKED AS DATA, before the picture
    /// is asked for. A new account has none, and the picture's address
    /// (`/avatar/<account>`) then answers "not found": a page that asked it
    /// for each account it showed logged an error for each (seen 2026-12-10
    /// in the Wallet and in Forum). `avatar(account)` is the picture's path
    /// on this service's site, or empty; it follows the file in the
    /// person's own files, and needs no profile to have been set.
    #[psibase::test_case(packages("Profiles"))]
    fn a_picture_is_a_file_of_the_persons_own_files(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let (alice, bob) = (account!("alice"), account!("bob"));
        chain.new_account(alice)?;
        chain.new_account(bob)?;
        // None yet: the answer is empty, and it is the address that would say "not found".
        assert_eq!(says(&chain, "alice"), "");
        assert_eq!(picture_of(&chain, "alice").status, 404);

        // WHO WRITES: the person, and only under the grant they gave the
        // app in the file store. With none, nothing is stored.
        assert!(put_picture(&chain, alice, PNG).contains("has no grant"));
        assert_eq!(picture_of(&chain, "alice").status, 404);
        ipfs::Wrapper::push_from(&chain, alice).grant(SERVICE, QUOTA).get()?;
        assert_eq!(put_picture(&chain, alice, PNG), "");

        // It is served at the one address pages use, as a picture and as
        // nothing else: the type is read from its bytes; no browser reads
        // it as anything else (`nosniff`), and opened by itself it is a
        // document that can do nothing (`sandbox`, and nothing may load).
        let reply = picture_of(&chain, "alice");
        assert_eq!((reply.status, reply.contentType.as_str(), &reply.body[..]), (200, "image/png", PNG));
        assert_eq!(header(&reply, "X-Content-Type-Options"), "nosniff");
        assert_eq!(header(&reply, "Content-Security-Policy"), "sandbox; default-src 'none'");
        assert_eq!(header(&reply, "Cache-Control"), "no-cache");
        let tag = header(&reply, "ETag");
        assert_eq!(tag, format!("\"{}\"", ipfs_core::Cid::raw(ipfs_core::sha256(PNG))));
        assert!(reply.headers.iter().all(|h| !h.matches("Set-Cookie") && !h.matches("Location") && !h.matches("Access-Control-Allow-Origin")), "{:?}", reply.headers);
        // The browser's copy is still the one: no bytes again. HEAD: the same, without them.
        let kept = asked(&chain, "GET", "/avatar/alice", vec![HttpHeader::new("If-None-Match", &tag)]);
        assert_eq!((kept.status, kept.body.len()), (304, 0));
        let head = asked(&chain, "HEAD", "/avatar/alice", vec![]);
        assert_eq!((head.status, head.contentType.as_str(), head.body.len()), (200, "image/png", 0));
        assert_eq!(says(&chain, "alice"), "/avatar/alice");

        // It is in the person's files, where they see it and pay for it;
        // this service and `sites` hold nothing of it.
        let at = chain.http(&HttpRequest { host: "ipfs.psibase.io".into(), method: "GET".into(), target: "/@alice/apps/profiles/avatar".into(), contentType: "".into(), body: Vec::new().into(), headers: vec![] }).unwrap();
        assert_eq!((at.status, &at.body[..]), (200, PNG));
        assert!(psibase::services::sites::Wrapper::push(&chain).getProps(SERVICE, "/avatar/alice".into()).get().ok().flatten().is_none(), "sites holds a row for the picture");
        let package = include_str!("../../Cargo.toml");
        let needs = package.split("[package.metadata.psibase.dependencies]").nth(1).unwrap().split("\n[").next().unwrap();
        assert!(!needs.lines().any(|line| line.trim_start().starts_with("Sites")), "the package Profiles depends on Sites:\n{needs}");

        // Another account's is its own: nothing bob sends names alice's files.
        assert_eq!(says(&chain, "bob"), "");
        assert_eq!(picture_of(&chain, "bob").status, 404);
        ipfs::Wrapper::push_from(&chain, bob).grant(SERVICE, QUOTA).get()?;
        assert_eq!(put_picture(&chain, bob, JPEG), "");
        assert_eq!((picture_of(&chain, "bob").contentType.as_str(), &picture_of(&chain, "bob").body[..]), ("image/jpeg", JPEG));
        assert_eq!(&picture_of(&chain, "alice").body[..], PNG);

        // The person removes the file (here as the Files plugin does for
        // the app; in the Files page it is an ordinary delete): no picture.
        ipfs::Wrapper::push_from(&chain, alice).setAppPath(SERVICE, "avatar".into(), String::new()).get()?;
        chain.finish_block();
        chain.start_block();
        assert_eq!(says(&chain, "alice"), "");
        assert_eq!(picture_of(&chain, "alice").status, 404);
        assert_eq!(picture_of(&chain, "bob").status, 200);
        // ... and by their own delete of the whole folder.
        ipfs::Wrapper::push_from(&chain, bob).unpin("/apps/profiles".into()).get()?;
        chain.finish_block();
        chain.start_block();
        assert_eq!(picture_of(&chain, "bob").status, 404);
        Ok(())
    }

    /// THE FILE IS THE PERSON'S, SO ANYTHING MAY BE PUT THERE: by the
    /// account's own `setPath`, which no plugin checks. What is not a PNG,
    /// JPEG or WebP by its first bytes, or is larger than a picture may be,
    /// is NOT A PICTURE: the address says "not found" and the query says the
    /// account has none. What is served is never a page: a file that begins
    /// as a picture and goes on as a page is sent as a picture, to a
    /// browser that may not read it as anything else and may run nothing.
    #[psibase::test_case(packages("Profiles"))]
    fn only_a_picture_is_served_as_one(chain: psibase::Chain) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        ipfs::Wrapper::push_from(&chain, alice).grant(SERVICE, 4 << 20).get()?;
        let mut large = PNG.to_vec();
        large.resize(100 * 1024 + 1, 0);
        for (what, bytes) in [("a page", HTML), ("an SVG", SVG), ("a GIF", GIF), ("text", &b"hello"[..]), ("a picture of more than 100 KiB", &large[..])] {
            assert_eq!(put_picture(&chain, alice, bytes), "", "{what}");
            let reply = picture_of(&chain, "alice");
            assert_eq!(reply.status, 404, "{what} is served as a picture");
            assert!(!reply.contentType.contains("html") && !reply.contentType.contains("svg"), "{what}: {}", reply.contentType);
            assert_eq!(header(&reply, "X-Content-Type-Options"), "nosniff", "{what}");
            assert_eq!(says(&chain, "alice"), "", "{what}");
        }
        // The account's own write of the path, past every plugin.
        let page = stored(&chain, alice, HTML);
        ipfs::Wrapper::push_from(&chain, alice).setPath("/apps/profiles/avatar".into(), page).get()?;
        chain.finish_block();
        chain.start_block();
        assert_eq!(picture_of(&chain, "alice").status, 404);
        // A folder of that name, with a page in it.
        ipfs::Wrapper::push_from(&chain, alice).unpin("/apps/profiles/avatar".into()).get()?;
        ipfs::Wrapper::push_from(&chain, alice).mkdir("/apps/profiles/avatar".into()).get()?;
        let page = stored(&chain, alice, HTML);
        ipfs::Wrapper::push_from(&chain, alice).setPath("/apps/profiles/avatar/index.html".into(), page).get()?;
        chain.finish_block();
        chain.start_block();
        for target in ["/avatar/alice", "/avatar/alice/", "/avatar/alice/index.html"] {
            let reply = asked(&chain, "GET", target, vec![HttpHeader::new("Accept", "text/html")]);
            assert!(reply.status == 404 && !reply.contentType.contains("html"), "{target}: {} {}", reply.status, reply.contentType);
        }
        ipfs::Wrapper::push_from(&chain, alice).unpin("/apps/profiles/avatar".into()).get()?;
        // A file the account says is stored compressed (`avatar.br`: the
        // entry `avatar`), whatever its bytes are: not a picture, and the
        // query that names the account is answered all the same.
        for bytes in [PNG, HTML] {
            let id = stored(&chain, alice, bytes);
            ipfs::Wrapper::push_from(&chain, alice).setPath("/apps/profiles/avatar.br".into(), id).get()?;
            chain.finish_block();
            chain.start_block();
            assert_eq!(picture_of(&chain, "alice").status, 404);
            assert_eq!(says(&chain, "alice"), "");
        }
        ipfs::Wrapper::push_from(&chain, alice).unpin("/apps/profiles/avatar".into()).get()?;
        // A name that is not an account's; a path that would leave the folder.
        for target in ["/avatar/", "/avatar/Not%20An%20Account", "/avatar/..", "/avatar/alice/../../site/index.html"] {
            assert_eq!(asked(&chain, "GET", target, vec![]).status, 404, "{target}");
        }

        // Each kind that is a picture, as what its bytes say.
        for (kind, bytes) in [("image/jpeg", JPEG), ("image/webp", WEBP), ("image/png", PNG)] {
            assert_eq!(put_picture(&chain, alice, bytes), "", "{kind}");
            let reply = picture_of(&chain, "alice");
            assert_eq!((reply.status, reply.contentType.as_str(), &reply.body[..]), (200, kind, bytes));
        }
        // A picture that goes on as a page: a picture, and nothing else.
        let both = [PNG, HTML].concat();
        assert_eq!(put_picture(&chain, alice, &both), "");
        let reply = picture_of(&chain, "alice");
        assert_eq!((reply.status, reply.contentType.as_str()), (200, "image/png"));
        assert_eq!((header(&reply, "X-Content-Type-Options"), header(&reply, "Content-Security-Policy")), ("nosniff".to_string(), "sandbox; default-src 'none'".to_string()));
        Ok(())
    }
}

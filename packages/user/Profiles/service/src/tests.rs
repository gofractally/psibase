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

    // ---- the picture: a file of the person's own files ----

    use psibase::files_format::{self as files, Cid};
    use psibase::services::ipfs::{ChunkIn, Wrapper as Files};

    /// The beginnings of the four kinds of picture, each with a few bytes
    /// of its own after it.
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n a png";
    const JPEG: &[u8] = b"\xff\xd8\xff\xe0 a jpeg";
    const GIF: &[u8] = b"GIF89a a gif";
    const WEBP: &[u8] = b"RIFF\x1a\x00\x00\x00WEBPVP8  a webp";

    /// What is none of the four: pages, drawings (text), near misses,
    /// words, nothing.
    const OTHERS: [&[u8]; 9] = [
        b"<!DOCTYPE html><html><script>alert(1)</script></html>",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(1)</script></svg>",
        b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        b"\n <html><body onload=alert(1)>",
        b"GIF88a not a gif",
        b"RIFF",
        b"RIFF\x1a\x00\x00\x00WAVEfmt ",
        b"just words",
        b"",
    ];

    /// `bytes` stored in the file store by `who`, as anybody stores a file
    /// there, where a transaction can read them: its content id.
    fn stored(chain: &Chain, who: AccountNumber, bytes: &[u8]) -> Cid {
        stored_in(chain, who, bytes, files::OBJECTIVE)
    }

    /// `bytes` stored by `who` in that tier of the file store.
    fn stored_in(chain: &Chain, who: AccountNumber, bytes: &[u8], tier: u8) -> Cid {
        // (A file has at least one chunk: an empty file has one empty chunk.)
        let parts: Vec<&[u8]> = if bytes.is_empty() {
            vec![bytes]
        } else {
            bytes.chunks(files::CHUNK).collect()
        };
        let list: Vec<(files::Digest, u32)> = parts
            .iter()
            .map(|part| (files::sha256(part), part.len() as u32))
            .collect();
        for group in parts.chunks(files::MAX_CHUNKS_PER_ACTION) {
            let chunks = group
                .iter()
                .map(|part| ChunkIn {
                    hash: files::sha256(part),
                    data: part.to_vec(),
                })
                .collect();
            Files::push_from(chain, who)
                .putChunks(chunks, tier)
                .get()
                .unwrap();
        }
        let (id, nodes) = files::build_tree(&list);
        for node in nodes {
            Files::push_from(chain, who)
                .mkNode(node.digest, node.depth, node.children)
                .get()
                .unwrap();
        }
        id
    }

    /// `who` keeps `bytes` as the file `picture` of this app's folder in
    /// their OWN files, as the Files app's client plugin writes it for this
    /// app (`setAppPath`, within what a person lets Profiles keep there by
    /// default). Nothing is said to this service.
    fn kept(chain: &Chain, who: AccountNumber, bytes: &[u8]) -> Cid {
        let id = stored(chain, who, bytes);
        Files::push_from(chain, who)
            .setAppPath(SERVICE, crate::PICTURE_FILE.into(), id.to_string())
            .get()
            .unwrap();
        id
    }

    /// Where the picture is in a person's files, as the person names it
    /// in an edit of their own.
    fn place() -> String {
        format!("/{}/{}", crate::PICTURE_FOLDER, crate::PICTURE_FILE)
    }

    fn settle(chain: &Chain) {
        chain.finish_block();
        chain.start_block();
    }

    /// `GET <target>` on this app's own host, with these headers.
    fn asked(chain: &Chain, target: &str, headers: &[(&str, &str)]) -> HttpReply {
        chain
            .http(&HttpRequest {
                host: format!("{SERVICE}.psibase.io"),
                method: "GET".into(),
                target: target.into(),
                contentType: "".into(),
                body: Vec::new().into(),
                headers: headers
                    .iter()
                    .map(|(name, value)| HttpHeader::new(name, value))
                    .collect(),
            })
            .unwrap()
    }

    fn header(reply: &HttpReply, name: &str) -> String {
        reply
            .headers
            .iter()
            .find(|h| h.matches(name))
            .map(|h| h.value.to_string_lossy().to_string())
            .unwrap_or_default()
    }

    /// What `avatar(account)` answers, asked both ways.
    fn said(chain: &Chain, account: &str) -> serde_json::Value {
        asked_both_ways(chain, &format!(r#"{{ avatar(account: "{account}") }}"#))["data"]["avatar"]
            .clone()
    }

    /// AN ACCOUNT'S PICTURE IS A FILE OF ITS OWN FILES, AND THE SERVICE IS
    /// TOLD NOTHING BUT "THAT IS MY PICTURE": `setAvatar()` takes no id and
    /// no account, finds the sender's own file and records which it is.
    /// Whether an account has a picture is then answered as data
    /// (`avatar(account)`: the address on this app's own host, or empty),
    /// before the picture is asked for, and the address serves that
    /// account's file and nobody else's. A file that was stored and never
    /// said to be the picture is none; with no file, and with a folder of
    /// that name, there is nothing to say.
    #[psibase::test_case(packages("Profiles"))]
    fn a_picture_is_the_senders_own_file_and_whether_there_is_one_is_answered_as_data(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
        for account in [alice, bob, carol] {
            chain.new_account(account)?;
        }
        // None yet: the answer is empty, and it is the address that would say "not found".
        assert_eq!(said(&chain, "alice"), "");
        assert_eq!(asked(&chain, "/avatar/alice", &[]).status, 404);

        // Each stores a picture in their own files. A file is not a picture
        // until its owner says so.
        kept(&chain, alice, PNG);
        kept(&chain, bob, GIF);
        settle(&chain);
        assert_eq!(
            (said(&chain, "alice"), said(&chain, "bob")),
            ("".into(), "".into())
        );
        assert_eq!(asked(&chain, "/avatar/alice", &[]).status, 404);

        crate::Wrapper::push_from(&chain, alice).setAvatar().get()?;
        settle(&chain);
        // (The query the client plugin sends, with the profile beside it.)
        let whole = asked_both_ways(
            &chain,
            r#"query { profile(account: "alice") { displayName bio } avatar(account: "alice") }"#,
        );
        assert_eq!(
            whole["data"],
            serde_json::json!({ "profile": null, "avatar": "/avatar/alice" })
        );
        let hers = asked(&chain, "/avatar/alice", &[]);
        assert_eq!((hers.status, &hers.body[..]), (200, PNG));
        // Another account's is its own: bob has said nothing yet.
        assert_eq!(said(&chain, "bob"), "");
        assert_eq!(asked(&chain, "/avatar/bob", &[]).status, 404);

        crate::Wrapper::push_from(&chain, bob).setAvatar().get()?;
        settle(&chain);
        assert_eq!(said(&chain, "bob"), "/avatar/bob");
        let his = asked(&chain, "/avatar/bob", &[]);
        assert_eq!((his.status, &his.body[..]), (200, GIF));
        let hers = asked(&chain, "/avatar/alice", &[]);
        assert_eq!((hers.status, &hers.body[..]), (200, PNG));
        // An account whose name does not fit its number is written as the
        // text of the number (`#` and thirteen characters): its picture is
        // at that text, written into the address as an address is (`%23`).
        let long: psibase::AccountName = "tkbznonku".parse().unwrap();
        let dave = long.number();
        assert!(dave.is_hashed());
        chain.new_account(long)?;
        kept(&chain, dave, JPEG);
        crate::Wrapper::push_from(&chain, dave).setAvatar().get()?;
        settle(&chain);
        let path = format!("/avatar/{dave}");
        assert_eq!(said(&chain, "tkbznonku"), path.as_str());
        let theirs = asked(&chain, &path.replace('#', "%23"), &[]);
        assert_eq!((theirs.status, &theirs.body[..]), (200, JPEG));

        // (The address is the account's name and nothing more; a query on it is no part of the name.)
        assert_eq!(asked(&chain, "/avatar/alice?v=7", &[]).status, 200);
        for target in ["/avatar/", "/avatar/alice/x", "/avatar/Not%20An%20Account"] {
            assert_eq!(asked(&chain, target, &[]).status, 404, "{target}");
        }

        // No file: nothing to say, in plain words, and nothing is recorded.
        let refused = |who: AccountNumber| {
            crate::Wrapper::push_from(&chain, who)
                .setAvatar()
                .get()
                .expect_err("refused")
                .to_string()
        };
        let why = refused(carol);
        assert!(why.contains("there is no picture in your files"), "{why}");
        // A folder of that name is no file (carol's own edits of her files).
        kept(&chain, carol, JPEG);
        Files::push_from(&chain, carol).unpin(place()).get()?;
        Files::push_from(&chain, carol).mkdir(place()).get()?;
        let why = refused(carol);
        assert!(why.contains("there is no picture in your files"), "{why}");
        settle(&chain);
        assert_eq!(said(&chain, "carol"), "");
        assert_eq!(asked(&chain, "/avatar/carol", &[]).status, 404);
        Ok(())
    }

    /// A PICTURE IS ONE OF FOUR KINDS, BY HOW ITS BYTES BEGIN. The client
    /// plugin checks that before anything is stored; somebody who does not
    /// use it can store anything, so the service reads the file's first
    /// bytes when the account says "this is my picture" and refuses what is
    /// none of the four (a page, a drawing, text, nothing): nothing is
    /// recorded, the account has no picture, the address says "not found".
    /// And what is served states its type FROM THE BYTES, whatever the file
    /// is called and whatever the request asks for; says that the type
    /// stated is the type (`nosniff`); and that, opened by itself, it runs
    /// nothing and loads nothing (`sandbox; default-src 'none'`).
    #[psibase::test_case(packages("Profiles"))]
    fn a_picture_is_one_of_four_kinds_by_how_it_begins_and_is_never_served_as_a_page(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        // What a request may say it wants: none of it is used.
        let wants = [
            ("Accept", "text/html,image/svg+xml"),
            ("Content-Type", "text/html"),
        ];
        for (bytes, kind) in [
            (PNG, "image/png"),
            (JPEG, "image/jpeg"),
            (GIF, "image/gif"),
            (WEBP, "image/webp"),
        ] {
            let id = kept(&chain, alice, bytes);
            crate::Wrapper::push_from(&chain, alice).setAvatar().get()?;
            settle(&chain);
            let reply = asked(&chain, "/avatar/alice?type=text/html", &wants);
            assert_eq!((reply.status, &reply.body[..]), (200, bytes), "{kind}");
            assert_eq!(
                (
                    reply.contentType.as_str(),
                    header(&reply, "X-Content-Type-Options").as_str(),
                    header(&reply, "Content-Security-Policy").as_str(),
                    header(&reply, "ETag"),
                    header(&reply, "Cache-Control").as_str(),
                ),
                (
                    kind,
                    "nosniff",
                    "sandbox; default-src 'none'",
                    format!("\"{id}\""),
                    "no-cache"
                )
            );
        }
        // None of the four, put where the picture is by the account's own
        // edit of its files: saying "this is my picture" is refused.
        for bytes in OTHERS {
            let shown = String::from_utf8_lossy(bytes).to_string();
            kept(&chain, alice, bytes);
            let why = crate::Wrapper::push_from(&chain, alice)
                .setAvatar()
                .get()
                .expect_err(&shown)
                .to_string();
            assert!(why.contains("that file is not a picture"), "{shown}: {why}");
            settle(&chain);
            assert_eq!(said(&chain, "alice"), "", "{shown}");
            let reply = asked(&chain, "/avatar/alice", &wants);
            assert_eq!(reply.status, 404, "{shown}");
            assert!(
                bytes.is_empty() || !String::from_utf8_lossy(&reply.body).contains(&shown),
                "{shown}"
            );
            assert_eq!(reply.contentType.as_str(), "text/plain", "{shown}");
        }
        // (Nothing was recorded by what was refused: the picture she named
        // last, put back, is her picture as it was.)
        kept(&chain, alice, WEBP);
        settle(&chain);
        assert_eq!(said(&chain, "alice"), "/avatar/alice");
        let reply = asked(&chain, "/avatar/alice", &[]);
        assert_eq!((reply.status, &reply.body[..]), (200, WEBP));
        Ok(())
    }

    /// THE BYTES ARE STILL SERVED AS A STRANGER'S: the address finds the
    /// type in the bytes it is about to send, and where they are none of
    /// the four it sends nothing, whatever the file store's own reply calls
    /// them. (No action records such a file, so no request reaches this:
    /// it is held here, on the reply itself.)
    #[test]
    fn what_is_no_picture_is_not_answered_whatever_the_file_store_calls_it() {
        let id = Cid::raw(files::sha256(PNG)).to_bytes();
        let from_the_store = |bytes: &[u8], called: &str| HttpReply {
            status: 200,
            contentType: called.to_string(),
            body: bytes.to_vec(),
            headers: vec![HttpHeader::new("Content-Type", called)],
        };
        for bytes in OTHERS {
            for called in ["image/png", "text/html", "application/octet-stream"] {
                assert!(
                    crate::picture_reply(&id, from_the_store(bytes, called)).is_none(),
                    "{} as {called}",
                    String::from_utf8_lossy(bytes)
                );
            }
        }
        // (A picture is answered, as what its bytes are.)
        let reply =
            crate::picture_reply(&id, from_the_store(JPEG, "text/html")).expect("a picture");
        assert_eq!(
            (reply.contentType.as_str(), &reply.body[..]),
            ("image/jpeg", JPEG)
        );
    }

    /// ONLY THE FILE THE ACCOUNT SAID IS ITS PICTURE IS ITS PICTURE. The
    /// file is the account's own and may be replaced or taken out by any
    /// means; what is at the path then is not the picture until the account
    /// says so again, AND THE QUERY SAYS SO TOO: `avatar(account)` names the
    /// address only where the address serves (a page that draws what it is
    /// given would show a broken picture otherwise). A browser that names
    /// the file it has is told "not changed" only for that very file.
    #[psibase::test_case(packages("Profiles"))]
    fn only_the_file_the_account_said_is_its_picture_as_data_and_at_the_address(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        let first = kept(&chain, alice, PNG);
        crate::Wrapper::push_from(&chain, alice).setAvatar().get()?;
        settle(&chain);
        assert_eq!(said(&chain, "alice"), "/avatar/alice");
        assert_eq!(asked(&chain, "/avatar/alice", &[]).status, 200);

        // Another file at the same place, and nothing said: there is no
        // picture as data, and it is not served, by its bytes or as "not
        // changed", and neither is the one before.
        let second = kept(&chain, alice, JPEG);
        settle(&chain);
        assert_eq!(said(&chain, "alice"), "");
        let quoted = |id: &Cid| format!("\"{id}\"");
        for tags in [None, Some(quoted(&second)), Some(quoted(&first))] {
            let headers: Vec<(&str, &str)> = tags
                .iter()
                .map(|tag| ("If-None-Match", tag.as_str()))
                .collect();
            let reply = asked(&chain, "/avatar/alice", &headers);
            assert_eq!(reply.status, 404, "{tags:?}");
            assert_ne!(&reply.body[..], JPEG, "{tags:?}");
        }

        // Said: it is the picture.
        crate::Wrapper::push_from(&chain, alice).setAvatar().get()?;
        settle(&chain);
        assert_eq!(said(&chain, "alice"), "/avatar/alice");
        let reply = asked(&chain, "/avatar/alice", &[]);
        assert_eq!(
            (reply.status, &reply.body[..], header(&reply, "ETag")),
            (200, JPEG, quoted(&second))
        );
        // The browser has it: not sent again, and still nothing but a picture.
        let again = asked(
            &chain,
            "/avatar/alice",
            &[("If-None-Match", quoted(&second).as_str())],
        );
        assert_eq!(
            (
                again.status,
                again.body.len(),
                header(&again, "ETag"),
                header(&again, "X-Content-Type-Options").as_str(),
                header(&again, "Content-Security-Policy").as_str(),
            ),
            (
                304,
                0,
                quoted(&second),
                "nosniff",
                "sandbox; default-src 'none'"
            )
        );
        // The browser has the one before: this one is sent.
        let stale = asked(
            &chain,
            "/avatar/alice",
            &[("If-None-Match", quoted(&first).as_str())],
        );
        assert_eq!((stale.status, &stale.body[..]), (200, JPEG));

        // Taken out of the files by its owner: there is no picture, as
        // data and at the address.
        Files::push_from(&chain, alice).unpin(place()).get()?;
        settle(&chain);
        assert_eq!(said(&chain, "alice"), "");
        assert_eq!(asked(&chain, "/avatar/alice", &[]).status, 404);

        // Stored and said again: there is one.
        kept(&chain, alice, GIF);
        crate::Wrapper::push_from(&chain, alice).setAvatar().get()?;
        settle(&chain);
        assert_eq!(said(&chain, "alice"), "/avatar/alice");
        let reply = asked(&chain, "/avatar/alice", &[]);
        assert_eq!((reply.status, &reply.body[..]), (200, GIF));
        Ok(())
    }

    /// A PICTURE CAN ALWAYS BE TAKEN DOWN: `removeAvatar()` erases the
    /// service's row and asks nothing of the file store, so it is not
    /// refused where the file is already gone. The account then has no
    /// picture, as data and at the address.
    #[psibase::test_case(packages("Profiles"))]
    fn taking_the_picture_down_does_not_need_the_file(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, bob) = (account!("alice"), account!("bob"));
        chain.new_account(alice)?;
        chain.new_account(bob)?;
        for account in [alice, bob] {
            kept(&chain, account, PNG);
            crate::Wrapper::push_from(&chain, account)
                .setAvatar()
                .get()?;
        }
        settle(&chain);
        assert_eq!(
            (said(&chain, "alice"), said(&chain, "bob")),
            ("/avatar/alice".into(), "/avatar/bob".into())
        );

        // With the file still there.
        crate::Wrapper::push_from(&chain, alice)
            .removeAvatar()
            .get()?;
        settle(&chain);
        assert_eq!(said(&chain, "alice"), "");
        assert_eq!(asked(&chain, "/avatar/alice", &[]).status, 404);
        // (Bob's is bob's.)
        assert_eq!(asked(&chain, "/avatar/bob", &[]).status, 200);

        // With the file gone: bob took it out of his files himself.
        Files::push_from(&chain, bob).unpin(place()).get()?;
        crate::Wrapper::push_from(&chain, bob)
            .removeAvatar()
            .get()?;
        settle(&chain);
        assert_eq!(said(&chain, "bob"), "");
        assert_eq!(asked(&chain, "/avatar/bob", &[]).status, 404);
        Ok(())
    }

    /// ...AND WHERE THE ACCOUNT NO LONGER LETS THIS APP WRITE TO ITS FILES.
    /// Ending the app's place there takes nothing out (the file is the
    /// account's, and stays), so the picture stays until the account takes
    /// it down here; and that is one action of this service's own, with
    /// nothing of the file store's beside it (which is what the client
    /// plugin sends then: the file store would add no removal).
    #[psibase::test_case(packages("Profiles"))]
    fn the_picture_is_taken_down_also_where_the_account_ended_this_apps_place_in_its_files(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let carol = account!("carol");
        chain.new_account(carol)?;
        kept(&chain, carol, PNG);
        crate::Wrapper::push_from(&chain, carol).setAvatar().get()?;
        Files::push_from(&chain, carol).revoke(SERVICE).get()?;
        settle(&chain);
        assert_eq!(said(&chain, "carol"), "/avatar/carol");
        assert_eq!(asked(&chain, "/avatar/carol", &[]).status, 200);

        crate::Wrapper::push_from(&chain, carol)
            .removeAvatar()
            .get()?;
        settle(&chain);
        assert_eq!(said(&chain, "carol"), "");
        assert_eq!(asked(&chain, "/avatar/carol", &[]).status, 404);
        Ok(())
    }

    /// A PICTURE IS ONE STORED CHUNK, AS IT IS, THAT A TRANSACTION CAN READ:
    /// a larger file (the node sends its bytes itself, from several rows,
    /// and no service sees them), a file stored compressed, and a file
    /// whose bytes are kept where no action reads them (so that what kind
    /// it is could not be checked) are refused in plain words when the
    /// account says "this is my picture", and nothing is recorded. Only
    /// somebody who writes their files by hand has such a file there: the
    /// Files app's own write for an app is one readable chunk, bound by
    /// what the person lets the app keep.
    #[psibase::test_case(packages("Profiles"))]
    fn a_file_of_several_chunks_a_compressed_one_and_one_no_action_can_read_are_not_a_picture(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, bob, carol) = (account!("alice"), account!("bob"), account!("carol"));
        chain.new_account(alice)?;
        chain.new_account(bob)?;
        chain.new_account(carol)?;
        let refused = |who: AccountNumber| {
            crate::Wrapper::push_from(&chain, who)
                .setAvatar()
                .get()
                .expect_err("refused")
                .to_string()
        };
        // (Each has the app's folder, with a picture in it that was never
        // said to be one; what follows are their own edits of their files.)
        kept(&chain, alice, GIF);
        kept(&chain, bob, GIF);

        // One byte more than a chunk, beginning as a PNG does.
        let mut large = PNG.to_vec();
        large.resize(files::CHUNK + 1, 0);
        let id = stored(&chain, alice, &large);
        Files::push_from(&chain, alice)
            .setPath(place(), id.to_string())
            .get()?;
        let why = refused(alice);
        assert!(
            why.contains("a picture is one file of at most 1,048,576 bytes"),
            "{why}"
        );

        // Stored under the name the file store reads as "compressed".
        Files::push_from(&chain, bob).unpin(place()).get()?;
        let id = stored(&chain, bob, PNG);
        Files::push_from(&chain, bob)
            .setPath(format!("{}{}", place(), files::BR_ENDING), id.to_string())
            .get()?;
        let why = refused(bob);
        assert!(
            why.contains("a picture is stored as it is, not compressed"),
            "{why}"
        );

        // A picture's bytes, kept where every node has them and no action
        // reads them (bytes nobody stored the other way).
        const UNREAD: &[u8] = b"\x89PNG\r\n\x1a\n kept where no action reads";
        kept(&chain, carol, GIF);
        let id = stored_in(&chain, carol, UNREAD, files::REPLICATED);
        Files::push_from(&chain, carol)
            .setPath(place(), id.to_string())
            .get()?;
        let why = refused(carol);
        assert!(
            why.contains("a picture is stored where a transaction can read it"),
            "{why}"
        );

        settle(&chain);
        for account in ["alice", "bob", "carol"] {
            assert_eq!(said(&chain, account), "", "{account}");
            assert_eq!(
                asked(&chain, &format!("/avatar/{account}"), &[]).status,
                404,
                "{account}"
            );
        }

        // The same bytes stored where a transaction reads them: a picture.
        stored(&chain, carol, UNREAD);
        crate::Wrapper::push_from(&chain, carol).setAvatar().get()?;
        settle(&chain);
        assert_eq!(said(&chain, "carol"), "/avatar/carol");
        let reply = asked(&chain, "/avatar/carol", &[]);
        assert_eq!((reply.status, &reply.body[..]), (200, UNREAD));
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

    use profiles_core::ui::ProfilesUi;

    /// The profiles service's UI events of the blocks finished since last
    /// asked (the block being built is finished first): each with whether
    /// it was sent to everybody, and its data's length.
    fn changes(chain: &Chain) -> Vec<(bool, ProfilesUi, usize)> {
        chain.finish_block();
        chain.start_block();
        chain
            .take_events()
            .iter()
            .filter(|e| e.service == SERVICE && e.kind == 0)
            .map(|e| {
                let event = psibase::unpack_event(&e.event).expect("a UI event");
                (
                    event.readers.is_none(),
                    ProfilesUi::decode(event.r#type, &event.data).expect("a declared event"),
                    event.data.len(),
                )
            })
            .collect()
    }

    fn changed(
        account: AccountNumber,
        words: Option<(&str, &str)>,
        picture: Option<bool>,
        provider: Option<&str>,
    ) -> ProfilesUi {
        ProfilesUi::Changed {
            account,
            display_name: words.map(|w| psio::pssz::BoundedString(w.0.to_string())),
            bio: words.map(|w| psio::pssz::BoundedString(w.1.to_string())),
            picture,
            provider: provider.map(|p| psio::pssz::BoundedString(p.to_string())),
        }
    }

    /// EVERY CHANGE OF A PROFILE IS SAID ONCE, TO EVERYBODY, with the new
    /// value of what the action changed and nothing of what it did not:
    /// the words, the provider (named, and taken back), the picture (set,
    /// another set, and taken down). An action that is refused, one that
    /// changes nothing, and one that reads, say nothing.
    #[psibase::test_case(packages("Profiles"))]
    fn every_change_of_a_profile_is_one_event_to_everybody(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let (alice, bob) = (account!("alice"), account!("bob"));
        chain.new_account(alice)?;
        chain.new_account(bob)?;
        let only = |chain: &Chain, at: &str| {
            let mut all = changes(chain);
            assert_eq!(all.len(), 1, "{at}: one event: {all:?}");
            let (public, event, _) = all.remove(0);
            assert!(public, "{at}: to everybody");
            event
        };
        changes(&chain);

        crate::Wrapper::push_from(&chain, alice)
            .setProfile("Alice".into(), "Builds things".into())
            .get()?;
        assert_eq!(
            only(&chain, "setProfile"),
            changed(alice, Some(("Alice", "Builds things")), None, None)
        );

        crate::Wrapper::push_from(&chain, bob)
            .setProvider("https://node.example".into())
            .get()?;
        assert_eq!(
            only(&chain, "setProvider"),
            changed(bob, None, None, Some("https://node.example"))
        );
        crate::Wrapper::push_from(&chain, bob)
            .setProvider(String::new())
            .get()?;
        assert_eq!(
            only(&chain, "setProvider, none"),
            changed(bob, None, None, Some(""))
        );

        // The picture: said where it is another than before, and where it
        // is taken down. (Storing the file says nothing here: it is the
        // file store's.)
        kept(&chain, alice, PNG);
        assert_eq!(changes(&chain), vec![]);
        crate::Wrapper::push_from(&chain, alice).setAvatar().get()?;
        assert_eq!(
            only(&chain, "setAvatar"),
            changed(alice, None, Some(true), None)
        );
        crate::Wrapper::push_from(&chain, alice).setAvatar().get()?;
        assert_eq!(changes(&chain), vec![], "the same file again");
        kept(&chain, alice, GIF);
        crate::Wrapper::push_from(&chain, alice).setAvatar().get()?;
        assert_eq!(
            only(&chain, "setAvatar, another file"),
            changed(alice, None, Some(true), None)
        );
        crate::Wrapper::push_from(&chain, alice)
            .removeAvatar()
            .get()?;
        assert_eq!(
            only(&chain, "removeAvatar"),
            changed(alice, None, Some(false), None)
        );
        crate::Wrapper::push_from(&chain, alice)
            .removeAvatar()
            .get()?;
        assert_eq!(changes(&chain), vec![], "no picture to take down");

        // Refused, and read: nothing is said.
        assert!(crate::Wrapper::push_from(&chain, bob)
            .setAvatar()
            .get()
            .is_err());
        assert!(crate::Wrapper::push_from(&chain, alice)
            .setProvider("node.example".into())
            .get()
            .is_err());
        crate::Wrapper::push(&chain).getProfile(alice).get()?;
        crate::Wrapper::push(&chain).getProvider(bob).get()?;
        assert_eq!(changes(&chain), vec![]);
        Ok(())
    }

    /// A DISPLAY NAME IS AT MOST 50 CHARACTERS AND THE WORDS ABOUT ONESELF
    /// 300, counted as characters: one more of either is refused in plain
    /// words and changes nothing; exactly that many are taken, also of the
    /// characters that take the most bytes, and the event that says them
    /// is within what an event may be.
    #[psibase::test_case(packages("Profiles"))]
    fn a_profile_longer_than_its_limits_is_refused(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let alice = account!("alice");
        chain.new_account(alice)?;
        crate::Wrapper::push_from(&chain, alice)
            .setProfile("Alice".into(), "Builds things".into())
            .get()?;
        changes(&chain);
        let refused = |name: String, bio: String, why: &str| {
            let error = crate::Wrapper::push_from(&chain, alice)
                .setProfile(name, bio)
                .get()
                .expect_err("refused")
                .to_string();
            assert!(error.contains(why), "{error}");
        };
        // (A character of two bytes: 50 of them are 100 bytes, and are 50.)
        refused(
            "é".repeat(crate::MAX_DISPLAY_NAME + 1),
            String::new(),
            "a display name is at most 50 characters",
        );
        refused(
            String::new(),
            "é".repeat(crate::MAX_BIO + 1),
            "the words about yourself are at most 300 characters",
        );
        assert_eq!(changes(&chain), vec![]);
        assert_eq!(
            crate::Wrapper::push(&chain)
                .getProfile(alice)
                .get()?
                .map(|row| (row.display_name, row.bio)),
            Some(("Alice".to_string(), "Builds things".to_string()))
        );
        // At the limits, in characters of four bytes, with the longest provider.
        let (name, bio) = (
            "\u{1F600}".repeat(crate::MAX_DISPLAY_NAME),
            "\u{1F600}".repeat(crate::MAX_BIO),
        );
        crate::Wrapper::push_from(&chain, alice)
            .setProfile(name.clone(), bio.clone())
            .get()?;
        let said = changes(&chain);
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(said[0].1, changed(alice, Some((&name, &bio)), None, None));
        assert!(
            said[0].2 <= profiles_core::MAX_CHANGED_DATA
                && profiles_core::MAX_CHANGED_DATA <= profiles_core::MAX_EVENT_DATA,
            "{} bytes",
            said[0].2
        );
        let origin = format!("https://{}", "a".repeat(crate::MAX_PROVIDER - 8));
        assert!(crate::valid_provider(&origin));
        crate::Wrapper::push_from(&chain, alice)
            .setProvider(origin.clone())
            .get()?;
        let said = changes(&chain);
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(said[0].1, changed(alice, None, None, Some(&origin)));
        Ok(())
    }
}

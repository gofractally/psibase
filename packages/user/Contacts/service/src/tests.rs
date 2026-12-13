#[cfg(test)]
mod tests {
    use psibase::*;

    const SERVICE: AccountNumber = account!("contacts");

    #[psibase::test_case(packages("Contacts"))]
    fn package_installs(_chain: psibase::Chain) -> Result<(), psibase::Error> {
        Ok(())
    }

    /// The schema changes only when the service's code does, so the reply
    /// to `GET /pql-schema` is tagged with the hash of the code that wrote
    /// it: a browser that kept it asks "still that one?" and is told so in
    /// a reply with no body, and at an address that names the code
    /// (`?v=<the hash>`) it is kept without asking at all
    /// (gofractally/psibase#2315; psibase `serve_pql`).
    #[psibase::test_case(packages("Contacts"))]
    fn the_schema_is_tagged_with_the_code_that_wrote_it(
        chain: psibase::Chain,
    ) -> Result<(), psibase::Error> {
        let ask = |target: &str, headers: &[(&str, &str)]| {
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
        };
        let header = |reply: &HttpReply, name: &str| {
            reply
                .headers
                .iter()
                .find(|h| h.matches(name))
                .map(|h| h.value.to_string_lossy().to_string())
                .unwrap_or_default()
        };
        let code = chain
            .kv_get::<CodeRow, _>(CodeRow::DB, &code_key(SERVICE))
            .unwrap()
            .unwrap()
            .codeHash;
        let hex: String = code.iter().map(|b| format!("{b:02x}")).collect();
        let tag = format!("\"{hex}\"");

        let schema = ask("/pql-schema", &[]);
        assert_eq!(
            (schema.status, schema.contentType.as_str()),
            (200, "application/octet-stream")
        );
        assert!(!schema.body.is_empty());
        assert_eq!(header(&schema, "ETag"), tag);
        assert_eq!(header(&schema, "Cache-Control"), "no-cache");
        // A page of another origin (the supervisor) may read it, and its tag.
        assert_eq!(header(&schema, "Access-Control-Allow-Origin"), "*");
        assert!(header(&schema, "Access-Control-Expose-Headers").contains("ETag"));

        // "Still that one?": yes, with no body; a weak tag and a list count.
        for value in [
            tag.clone(),
            format!("W/{tag}"),
            format!("\"other\", {tag}"),
            "*".to_string(),
        ] {
            let same = ask("/pql-schema", &[("If-None-Match", &value)]);
            assert_eq!((same.status, same.body.len()), (304, 0), "{value}");
            assert_eq!(header(&same, "ETag"), tag);
            assert_eq!(header(&same, "Cache-Control"), "no-cache");
            assert_eq!(header(&same, "Access-Control-Allow-Origin"), "*");
        }
        // Another tag (the code changed since): the schema again.
        let other = ask("/pql-schema", &[("If-None-Match", "\"0123\"")]);
        assert_eq!((other.status, &other.body), (200, &schema.body));

        // The address names the code: kept for good. Another code's name is not.
        let named = ask(&format!("/pql-schema?v={hex}"), &[]);
        assert_eq!((named.status, &named.body), (200, &schema.body));
        assert_eq!(
            header(&named, "Cache-Control"),
            "max-age=31536000, immutable"
        );
        let upper = ask(&format!("/pql-schema?v={}", hex.to_uppercase()), &[]);
        assert_eq!(
            header(&upper, "Cache-Control"),
            "max-age=31536000, immutable"
        );
        let stale = ask(&format!("/pql-schema?v={}", "0".repeat(64)), &[]);
        assert_eq!(
            (stale.status, header(&stale, "Cache-Control").as_str()),
            (200, "no-cache")
        );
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
    #[psibase::test_case(packages("Contacts"))]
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
        // The client plugin's query, as it writes it: several accounts in
        // one query, each under an alias.
        let asked = r#"query { a0: exists(account: "alice") a1: exists(account: "nobody") a2: exists(account: "contacts") }"#;
        let answer = asked_both_ways(&chain, asked);
        assert_eq!(
            answer,
            serde_json::json!({ "data": { "a0": true, "a1": false, "a2": true } })
        );

        // The doors: the schema and pql, and nothing of GraphQL of its own.
        let schema = chain.get(SERVICE, "/pql-schema")?;
        assert_eq!(
            (schema.status, schema.contentType.as_str()),
            (200, "application/octet-stream")
        );
        let sdl = String::from_utf8_lossy(&chain.get(SERVICE, "/graphql")?.body).to_string();
        assert!(sdl.contains("exists("), "{sdl}");
        let graphiql = chain.get(SERVICE, "/graphiql.html")?;
        assert!(
            graphiql.status != 200 || !String::from_utf8_lossy(&graphiql.body).contains("GraphiQL"),
            "no GraphiQL page is served"
        );
        let bad = asked_both_ways(&chain, r#"{ exists(account: "Not An Account")  }"#);
        assert!(
            bad.get("data").is_none() && bad["errors"][0]["message"].is_string(),
            "{bad}"
        );
        Ok(())
    }
}
